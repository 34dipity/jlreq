// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! End-to-end acceptance tests for the draw-ready high-level API.

mod boundary_support;
mod condition_support;
mod equality_support;
mod options_support;

use boundary_support::FixtureError;
use condition_support::ensure;
use equality_support::ensure_eq;
use options_support::layout_options;
mod inequality_support;
use inequality_support::ensure_ne;

use std::error::Error;
use std::ops::Range;
use std::sync::Arc;

use jlreq::{
    Affinity, Alignment, BaseDirection, CoordinateTransform, DocumentBuilder, FontLibrary,
    FontSize, FontSlant, FontStyle, FontVariation, LayoutEngine, LayoutError, LayoutOptions,
    LineExtent, OpenTypeFeature, OpenTypeTag, Point, Rect, Resource, ResourceLimits, RubyKind,
    RubyRun, ScriptPosition, Severity, SpanStyle, TextRole, WritingMode,
};

fn bytes(data: &'static [u8]) -> Arc<[u8]> {
    Arc::from(data)
}

fn fixture_fonts() -> Result<(FontLibrary, jlreq::FontId, jlreq::FontId), LayoutError> {
    let mut fonts = FontLibrary::new();
    fonts.register_face(
        bytes(font_test_data::NOTO_SANS_JP_CFF),
        jlreq::FontFaceOptions::new("Noto Sans JP", FontStyle::NORMAL).with_index(0),
    )?;
    let arabic = fonts.register_face(
        bytes(rwml_fonts::noto_sans_arabic_subset()),
        jlreq::FontFaceOptions::new("Vazirmatn", FontStyle::NORMAL).with_index(0),
    )?;
    let emoji = fonts.register_face(
        bytes(font_test_data::NOTO_COLOR_EMOJI_FLAGS),
        jlreq::FontFaceOptions::new("Noto Color Emoji", FontStyle::NORMAL).with_index(0),
    )?;
    fonts.register_face(
        bytes(font_test_data::TINOS_SUBSET),
        jlreq::FontFaceOptions::new("Tinos", FontStyle::NORMAL).with_index(0),
    )?;
    Ok((fonts, arabic, emoji))
}

fn range_of(text: &str, needle: &str) -> std::io::Result<Range<usize>> {
    let start = text
        .find(needle)
        .ok_or_else(|| std::io::Error::other(format!("{needle:?} is absent")))?;
    let end = start
        .checked_add(needle.len())
        .ok_or_else(|| std::io::Error::other("match exceeds the source"))?;
    Ok(start..end)
}

fn expected_layout_error<T>(result: Result<T, LayoutError>) -> Result<LayoutError, FixtureError> {
    match result {
        Err(error) => Ok(error),
        Ok(_) => Err(FixtureError::Mismatch(
            "operation unexpectedly succeeded".to_owned(),
        )),
    }
}

#[test]
fn plain_horizontal_and_vertical_text_are_draw_ready() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let text = "日本語A12";
    let horizontal = jlreq::layout(text, &fonts, layout_options(240.0, 16.0)?)?;
    ensure_ne!(horizontal.lines(), []);
    ensure_ne!(horizontal.fonts(), []);
    ensure!(horizontal.glyphs().all(|glyph| {
        let range = glyph.source_range();
        range.start <= range.end && range.end <= text.len()
    }));

    let vertical = jlreq::layout(
        text,
        &fonts,
        layout_options(240.0, 16.0)?.with_writing_mode(WritingMode::VerticalRl),
    )?;
    ensure!(
        vertical
            .glyphs()
            .any(|glyph| glyph.transform() == CoordinateTransform::RotateClockwise),
        "Latin text is rotated in vertical composition"
    );
    ensure!(vertical.lines().iter().all(|line| {
        line.writing_mode() == WritingMode::VerticalRl && line.origin().x_26_6() <= 0
    }));

    ensure_eq!(horizontal.writing_mode(), WritingMode::HorizontalTb);
    ensure_eq!(vertical.writing_mode(), WritingMode::VerticalRl);
    ensure_eq!(vertical.options().writing_mode(), WritingMode::VerticalRl);
    ensure_eq!(
        vertical.options().line_extent(),
        LineExtent::try_new(240.0)?
    );
    let relayout = jlreq::layout(text, &fonts, vertical.options().clone())?;
    ensure_eq!(relayout, vertical);
    Ok(())
}

/// §3.1.6 reaches ordinary prose, without the author saying anything.
///
/// The section states one em after a dividing punctuation mark at the end of a sentence,
/// nothing after one a closing bracket follows, and an optional amount around one used in the middle of a sentence.
/// Which of the three an occurrence is has to be inferred, and `docs/decisions/sentence-terminator-inference.md` records that the inference is UAX
/// #29's own sentence boundary. A caller who disagrees says so — `TextRole::Plain`
/// suppresses the inference and `TextRole::SentenceMedial` overrides it — which is what this asserts beside the default, because a default nobody can leave is not a default.
#[test]
fn a_sentence_final_mark_opens_one_em_without_the_author_saying_so() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let text = "本当ですか？そうです。";
    let gap = |layout: &jlreq::TextLayout| -> std::io::Result<f32> {
        let mark = range_of(text, "？")?;
        let next = range_of(text, "そ")?;
        let edge = |wanted: &Range<usize>, cell: fn(Rect) -> f32| {
            layout
                .glyphs()
                .filter(|glyph| glyph.source_range() == *wanted)
                .map(|glyph| cell(glyph.cell_bounds()))
                .fold(None::<f32>, |found, value| {
                    Some(found.map_or(value, |held: f32| held.max(value)))
                })
        };
        let end = edge(&mark, |cell: Rect| cell.x() + cell.width())
            .ok_or_else(|| std::io::Error::other("the mark was not placed"))?;
        let start = edge(&next, Rect::x)
            .ok_or_else(|| std::io::Error::other("the next character was not placed"))?;
        Ok(start - end)
    };

    let inferred = jlreq::layout(text, &fonts, layout_options(400.0, 16.0)?)?;
    let opened = gap(&inferred)?;
    ensure!(
        (opened - 16.0).abs() < 0.5,
        "one em of 16 stands after the sentence-final mark, not {opened}"
    );

    let mut document = DocumentBuilder::new(text);
    document.span(0..text.len(), SpanStyle::plain().with_role(TextRole::Plain))?;
    let plain = jlreq::layout_document(&document.build()?, &fonts, layout_options(400.0, 16.0)?)?;
    let solid = gap(&plain)?;
    ensure!(
        solid.abs() < 0.5,
        "TextRole::Plain leaves the boundary solid, not {solid}"
    );
    Ok(())
}

#[test]
fn only_a_replaced_iteration_mark_draws_the_preceding_ideograph_at_line_head()
-> Result<(), Box<dyn Error>> {
    use jlreq::style::IterationMarkAtLineHead::{Permitted, Replaced};

    let mut fonts = FontLibrary::new();
    fonts.register_font(bytes(font_test_data::varc::CJK_6868))?;
    let replaced = jlreq::Style::builder()
        .iteration_mark_at_line_head(Replaced)
        .build()?;
    let permitted = jlreq::Style::builder()
        .iteration_mark_at_line_head(Permitted)
        .build()?;
    let source = "桨々";
    for mode in WritingMode::ALL {
        for (paragraph, width, at_head, repeat) in [
            (replaced, 16.0, true, true),
            (permitted, 16.0, true, false),
            (replaced, 80.0, false, false),
        ] {
            let mut document = DocumentBuilder::new(source);
            document.discretionary_break("桨".len())?;
            document.paragraph_style(
                0..source.len(),
                jlreq::ParagraphStyle::new().with_style(paragraph),
            )?;
            let layout = jlreq::layout_document(
                &document.build()?,
                &fonts,
                layout_options(width, 16.0)?.with_writing_mode(mode),
            )?;
            ensure_eq!(layout.lines().len(), if at_head { 2 } else { 1 });
            let glyphs: Vec<_> = layout.glyphs().collect();
            let [base, mark] = glyphs.as_slice() else {
                return Err("expected one glyph per character".into());
            };
            ensure_ne!(base.glyph_id(), 0_u32);
            ensure_eq!(mark.source_range(), "桨".len()..source.len());
            ensure_eq!(mark.glyph_id() == base.glyph_id(), repeat);
        }
    }
    Ok(())
}

#[test]
fn the_second_warichu_lane_is_a_line_head_for_an_iteration_mark() -> Result<(), Box<dyn Error>> {
    use jlreq::style::IterationMarkAtLineHead::Replaced;

    let mut fonts = FontLibrary::new();
    fonts.register_font(bytes(font_test_data::varc::CJK_6868))?;
    let source = "前桨々後";
    let mut document = DocumentBuilder::new(source);
    document.warichu(range_of(source, "桨々")?)?;
    let document = document.build()?;
    let style = jlreq::Style::builder()
        .iteration_mark_at_line_head(Replaced)
        .build()?;
    for mode in WritingMode::ALL {
        let layout = jlreq::layout_document(
            &document,
            &fonts,
            layout_options(128.0, 16.0)?
                .with_style(style)
                .with_writing_mode(mode),
        )?;
        ensure_eq!(layout.lines().len(), 1);
        let glyphs: Vec<_> = layout.glyphs().collect();
        let [_, base, mark, _] = glyphs.as_slice() else {
            return Err("expected both lanes inside the same line".into());
        };
        ensure_eq!(mark.source_range(), range_of(source, "々")?);
        ensure_ne!(base.glyph_id(), 0_u32);
        ensure_eq!(mark.glyph_id(), base.glyph_id());
    }
    Ok(())
}

#[test]
fn bidi_fallback_and_missing_glyphs_preserve_source_ranges() -> Result<(), Box<dyn Error>> {
    let (fonts, arabic, emoji) = fixture_fonts()?;
    let text = "日本語 abc مرحبا 🇪🇨";
    let layout = jlreq::layout(
        text,
        &fonts,
        layout_options(640.0, 18.0)?.with_base_direction(BaseDirection::Auto),
    )?;
    ensure!(layout.glyphs().any(|glyph| glyph.bidi_level() % 2 == 1));
    ensure!(layout.glyphs().any(|glyph| glyph.font_id() == &arabic));
    ensure!(layout.glyphs().any(|glyph| glyph.font_id() == &emoji));
    ensure!(
        layout
            .glyphs()
            .all(|glyph| glyph.source_range().end <= text.len())
    );

    let missing_text = "\u{10ffff}";
    let missing = jlreq::layout(missing_text, &fonts, layout_options(80.0, 16.0)?)?;
    ensure!(
        missing
            .diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.code() == "font.missing-glyph")
    );
    ensure!(missing.glyphs().all(|glyph| glyph.source_range() == (0..4)));
    Ok(())
}

#[test]
fn sparse_retained_font_ids_are_resolved_through_layout_lookup() -> Result<(), Box<dyn Error>> {
    let (fonts, arabic, emoji) = fixture_fonts()?;
    let greeting = "\u{645}\u{631}\u{62d}\u{628}\u{627}";
    let layout = jlreq::layout(greeting, &fonts, layout_options(240.0, 18.0)?)?;
    ensure_eq!(layout.fonts().len(), 1);
    ensure_eq!(layout.fonts()[0].id(), &arabic);
    ensure!(layout.font(&emoji).is_none());
    for glyph in layout.glyphs() {
        let resource = layout
            .font(glyph.font_id())
            .ok_or_else(|| std::io::Error::other("glyph font was not retained"))?;
        ensure_eq!(resource.id(), &arabic);
        ensure_eq!(resource.bytes(), rwml_fonts::noto_sans_arabic_subset());
        ensure_eq!(resource.face_index(), 0);
    }
    Ok(())
}

#[test]
fn paragraph_breaks_tabs_and_empty_input_are_defined() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let text = "A\r\nB\u{2028}C\tD\n";
    let layout = jlreq::layout(text, &fonts, layout_options(160.0, 16.0)?)?;
    ensure!(layout.lines().len() >= 4);
    ensure!(layout.glyphs().all(|glyph| {
        text.get(glyph.source_range())
            .is_some_and(|piece| !matches!(piece, "\r" | "\n" | "\r\n" | "\u{2028}"))
    }));

    let empty = jlreq::layout(
        "",
        &fonts,
        layout_options(160.0, 16.0)?.with_writing_mode(WritingMode::VerticalRl),
    )?;
    ensure_eq!(empty.lines(), []);
    ensure_eq!(empty.glyphs().count(), 0);
    ensure_eq!(empty.writing_mode(), WritingMode::VerticalRl);
    ensure_eq!(empty.options().writing_mode(), WritingMode::VerticalRl);
    Ok(())
}

#[test]
fn ttc_variations_and_features_reach_the_shaper() -> Result<(), Box<dyn Error>> {
    let mut collection = FontLibrary::new();
    collection.register_face(
        bytes(font_test_data::ttc::TTC),
        jlreq::FontFaceOptions::new("Fixture TTC", FontStyle::NORMAL).with_index(0),
    )?;
    expected_layout_error(collection.register_face(
        bytes(font_test_data::ttc::TTC),
        jlreq::FontFaceOptions::new("bad face", FontStyle::NORMAL).with_index(u32::MAX),
    ))?;

    let mut variable = FontLibrary::new();
    variable.register_face(
        bytes(font_test_data::VAZIRMATN_VAR),
        jlreq::FontFaceOptions::new("Vazirmatn", FontStyle::NORMAL).with_index(0),
    )?;
    let weight = FontVariation::try_new(OpenTypeTag::try_new("wght")?, 700.0)?;
    let liga = OpenTypeFeature::new(OpenTypeTag::try_new("liga")?, 1);
    let options = layout_options(320.0, 18.0)?
        .with_variation(weight)
        .with_feature(liga);
    let layout = jlreq::layout("A", &variable, options)?;
    ensure!(layout.glyphs().all(|glyph| glyph.glyph_id() != 0));
    Ok(())
}

#[test]
fn resolved_size_variations_and_draw_cells_match_shaping_runs() -> Result<(), Box<dyn Error>> {
    let mut fonts = FontLibrary::new();
    let id = fonts.register_face(
        bytes(font_test_data::VAZIRMATN_VAR),
        jlreq::FontFaceOptions::new("Vazirmatn", FontStyle::NORMAL).with_index(0),
    )?;
    let global = FontVariation::try_new(OpenTypeTag::try_new("wght")?, 450.0)?;
    let span_value = FontVariation::try_new(OpenTypeTag::try_new("wght")?, 725.0)?;
    let mut builder = DocumentBuilder::new("abc");
    builder.span(
        0..3,
        SpanStyle::plain()
            .with_font_size(FontSize::try_new(20.0)?)
            .with_variation(span_value),
    )?;
    let layout = jlreq::layout_document(
        &builder.build()?,
        &fonts,
        layout_options(240.0, 16.0)?.with_variation(global),
    )?;
    let glyphs = layout.glyphs().collect::<Vec<_>>();
    ensure!(glyphs.len() >= 2);
    let shared_axes = glyphs[0].variations().as_ptr();
    for glyph in glyphs {
        ensure_eq!(glyph.font_id(), &id);
        ensure_eq!(glyph.font_size().to_bits(), 20.0_f32.to_bits());
        ensure_eq!(glyph.font_size_26_6().units(), 20 * 64);
        ensure_eq!(glyph.variations(), [span_value]);
        ensure_eq!(glyph.variations().as_ptr(), shared_axes);
        ensure_eq!(
            glyph.draw_origin().x_26_6(),
            glyph.origin().x_26_6() + glyph.offset().x_26_6()
        );
        ensure_eq!(
            glyph.draw_origin().y_26_6(),
            glyph.origin().y_26_6() + glyph.offset().y_26_6()
        );
        let cell = glyph.cell_bounds();
        ensure!(cell.width_26_6() > 0 && cell.height_26_6() > 0);
    }
    let resource = layout
        .font(&id)
        .ok_or_else(|| std::io::Error::other("variable font was not retained"))?;
    ensure_eq!(resource.default_variations(), []);
    ensure!(resource.synthesis().is_empty());
    ensure!(layout.bounds().is_some());
    Ok(())
}

#[test]
fn paragraph_progress_uses_actual_line_cells_and_applies_gap_once() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let gap = 3 * 64;
    for mode in WritingMode::ALL {
        let plain = jlreq::layout(
            "A\nB",
            &fonts,
            layout_options(240.0, 16.0)?
                .with_writing_mode(mode)
                .with_line_gap(3.0)?,
        )?;
        ensure_eq!(plain.lines().len(), 2);
        if mode == WritingMode::HorizontalTb {
            ensure_eq!(
                plain.lines()[1].origin().y_26_6() - plain.lines()[0].origin().y_26_6(),
                19 * 64
            );
        } else {
            ensure_eq!(
                plain.lines()[0].origin().x_26_6() - plain.lines()[1].origin().x_26_6(),
                19 * 64
            );
        }

        let mut builder = DocumentBuilder::new("漢注\n字");
        let size = FontSize::try_new(40.0)?;
        builder.span(0..6, SpanStyle::plain().with_font_size(size))?;
        builder.group_ruby(0..3, "かん")?;
        builder.warichu(3..6)?;
        let layout = jlreq::layout_document(
            &builder.build()?,
            &fonts,
            layout_options(240.0, 16.0)?
                .with_writing_mode(mode)
                .with_line_gap(3.0)?,
        )?;
        ensure_eq!(layout.lines().len(), 2);
        let first = layout.lines()[0].bounds();
        let second = layout.lines()[1].bounds();
        if mode == WritingMode::HorizontalTb {
            ensure!(second.y_26_6() >= first.y_26_6() + first.height_26_6() + gap);
        } else {
            ensure!(second.x_26_6() + second.width_26_6() <= first.x_26_6() - gap);
        }
    }
    Ok(())
}

#[test]
fn all_typed_constructs_and_ruby_modes_are_automatically_shaped() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let text = "漢12強注割振字合上式";
    let mut builder = DocumentBuilder::new(text);
    builder.group_ruby(range_of(text, "漢")?, "かん")?;
    builder.tate_chu_yoko(range_of(text, "12")?)?;
    builder.emphasis_dots(range_of(text, "強")?, '・')?;
    builder.warichu(range_of(text, "注")?)?;
    let furiwake = range_of(text, "割振")?;
    let furiwake_split = furiwake.start + "割".len();
    builder.furiwake(furiwake, 2, 0.0)?;
    builder.mandatory_break(furiwake_split)?;
    builder.jidori(range_of(text, "字")?, 2)?;
    builder.reference_mark(range_of(text, "合")?, "*")?;
    builder.script(range_of(text, "上")?, "2", ScriptPosition::Superscript)?;
    builder.formula(range_of(text, "式")?)?;
    let document = builder.build()?;
    ensure_eq!(document.construct_count(), 9);
    let layout = jlreq::layout_document(
        &document,
        &fonts,
        layout_options(800.0, 20.0)?.with_writing_mode(WritingMode::VerticalRl),
    )?;
    ensure!(layout.glyphs().any(|glyph| glyph.annotation().is_some()));
    ensure!(
        layout
            .glyphs()
            .any(|glyph| glyph.transform() == CoordinateTransform::TateChuYoko)
    );

    let mut mono = DocumentBuilder::new("漢");
    mono.mono_ruby(0..3, ["字"])?;
    let mono = mono.build()?;
    let mono_layout = jlreq::layout_document(&mono, &fonts, layout_options(120.0, 16.0)?)?;
    ensure!(
        mono_layout
            .glyphs()
            .any(|glyph| glyph.annotation().is_some())
    );

    let mut jukugo = DocumentBuilder::new("漢");
    jukugo.jukugo_ruby(0..3, ["字"])?;
    let jukugo = jukugo.build()?;
    let jukugo_layout = jlreq::layout_document(&jukugo, &fonts, layout_options(120.0, 16.0)?)?;
    ensure!(
        jukugo_layout
            .glyphs()
            .any(|glyph| glyph.annotation().is_some())
    );
    Ok(())
}

#[test]
fn one_reading_per_base_survives_replay_and_wraps_in_both_modes() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let text = "前\n漢字";
    let mut mono = DocumentBuilder::new(text);
    mono.mono_ruby(4..10, ["かん", "じ"])?;
    let mut jukugo = DocumentBuilder::new(text);
    jukugo.jukugo_ruby(4..10, ["かん", "じ"].map(String::from))?;
    let runs = [RubyRun::new(4..7, 0..6), RubyRun::new(7..10, 6..9)];
    for (kind, document) in [
        (RubyKind::Mono, mono.build()?),
        (RubyKind::Jukugo, jukugo.build()?),
    ] {
        ensure_eq!(
            document.construct(0),
            Some(jlreq::InlineConstruct::Ruby {
                kind,
                base: 4..10,
                annotation: "かんじ",
                runs: &runs,
                scale: None,
            })
        );
        for mode in WritingMode::ALL {
            let options = layout_options(16.0, 16.0)?.with_writing_mode(mode);
            let bytes = jlreq::replay::write(&document, &options, &fonts);
            let saved = jlreq::replay::read(&bytes)?;
            ensure_eq!(saved.document(), &document);
            let layout = jlreq::layout_document(saved.document(), &fonts, options)?;
            ensure_eq!(
                layout
                    .lines()
                    .iter()
                    .map(jlreq::TextLine::range)
                    .collect::<Vec<_>>(),
                [0..3, 4..7, 7..10]
            );
            ensure!(
                layout
                    .diagnostics()
                    .iter()
                    .all(|item| item.code() != "layout.overfull")
            );
            ensure!(jlreq::verify::inspect(&layout).is_sound());
        }
    }
    Ok(())
}

#[test]
fn invalid_readings_preserve_the_builder_and_report_the_affected_range()
-> Result<(), Box<dyn Error>> {
    let mut builder = DocumentBuilder::new("前\n漢字");
    builder.group_ruby(0..3, "まえ")?;
    let before = builder.build()?;
    let missing = expected_layout_error(builder.mono_ruby(4..10, ["かん"]))?;
    let mut readings = ["かん", "じ", "余", "末"].into_iter();
    let extra = expected_layout_error(builder.jukugo_ruby(4..10, &mut readings))?;
    ensure_eq!(readings.next(), Some("末"));
    for error in [missing, extra] {
        ensure_eq!(error.code(), "document.ruby-reading-count");
        ensure_eq!(error.range(), Some(4..10));
    }
    let empty = expected_layout_error(builder.mono_ruby(4..10, ["かん", ""]))?;
    ensure_eq!(empty.code(), "document.empty-ruby-annotation");
    ensure_eq!(empty.range(), Some(7..10));
    for range in [4..4, 5..10, 4..9, 4..usize::MAX] {
        let error = expected_layout_error(builder.jukugo_ruby(range.clone(), ["かん", "じ"]))?;
        ensure_eq!(error.code(), "document.invalid-construct-range");
        ensure_eq!(error.range(), Some(range));
    }
    ensure_eq!(builder.build()?, before);
    Ok(())
}

#[test]
fn automatic_breaks_preserve_ruby_run_and_emphasis_boundaries() {
    let (fonts, _, _) = fixture_fonts().expect("valid fixture fonts");
    for mode in WritingMode::ALL {
        for kind in [Some(RubyKind::Mono), Some(RubyKind::Jukugo), None] {
            let mut document = DocumentBuilder::new("漢字");
            if let Some(kind) = kind {
                document
                    .ruby(
                        0..6,
                        "あい",
                        jlreq::RubyOptions::new(kind)
                            .with_runs([RubyRun::new(0..3, 0..3), RubyRun::new(3..6, 3..6)]),
                    )
                    .expect("valid ruby runs");
            } else {
                document.emphasis_dots(0..6, '・').expect("valid emphasis");
            }
            let layout = jlreq::layout_document(
                &document.build().expect("valid document"),
                &fonts,
                layout_options(16.0, 16.0)
                    .expect("positive measure")
                    .with_writing_mode(mode),
            )
            .expect("small document composes");
            assert_eq!(
                layout
                    .lines()
                    .iter()
                    .map(jlreq::TextLine::range)
                    .collect::<Vec<_>>(),
                [0..3, 3..6],
                "{mode:?} {kind:?}",
            );
            assert!(
                !layout
                    .diagnostics()
                    .iter()
                    .any(|item| item.code() == "layout.overfull")
            );
            assert!(jlreq::verify::inspect(&layout).is_sound());
        }
    }
}

#[test]
fn limits_fail_atomically_and_engine_remains_reusable() -> Result<(), Box<dyn Error>> {
    expected_layout_error(FontLibrary::new().register_font([0_u8; 8]))?;
    expected_layout_error(layout_options(f32::NAN, 16.0))?;
    expected_layout_error(layout_options(100.0, f32::INFINITY))?;

    let (fonts, _, _) = fixture_fonts()?;
    let limited = layout_options(200.0, 16.0)?.with_limits(
        ResourceLimits::default()
            .with_max_glyphs(1)
            .with_max_core_operations(64),
    );
    let mut engine = LayoutEngine::new();
    let failure = engine.layout("ABC", &fonts, limited);
    ensure!(matches!(
        failure,
        Err(LayoutError::ResourceLimit {
            resource: Resource::Glyphs,
            ..
        })
    ));

    let recovered = engine.layout("A", &fonts, layout_options(200.0, 16.0)?)?;
    ensure_ne!(recovered.lines(), []);
    let one_shot = jlreq::layout("A", &fonts, layout_options(200.0, 16.0)?)?;
    ensure_eq!(recovered, one_shot);
    Ok(())
}

#[test]
fn hit_caret_and_selection_round_trip_in_both_writing_modes() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    for mode in WritingMode::ALL {
        let layout = jlreq::layout(
            "A日本語مرحبا",
            &fonts,
            layout_options(420.0, 18.0)?.with_writing_mode(mode),
        )?;
        let first = layout
            .glyphs()
            .next()
            .ok_or_else(|| std::io::Error::other("fixture produced no glyph"))?;
        let hit = layout.hit_test(first.origin());
        ensure!(hit.byte_offset() <= layout.source().len());
        ensure!(
            layout
                .caret_rect(hit.byte_offset(), hit.affinity())
                .is_some()
        );
        ensure_ne!(layout.selection_rects(0..layout.source().len()), []);
    }
    Ok(())
}

#[test]
fn equal_layouts_keep_distinct_font_ids() -> Result<(), Box<dyn Error>> {
    let mut first_fonts = FontLibrary::new();
    let first_id = first_fonts.register_font(bytes(font_test_data::NOTO_SANS_JP_CFF))?;
    let mut second_fonts = FontLibrary::new();
    let second_id = second_fonts.register_font(bytes(font_test_data::NOTO_SANS_JP_CFF))?;
    let first = jlreq::layout("同一フォント", &first_fonts, layout_options(300.0, 16.0)?)?;
    let second = jlreq::layout("同一フォント", &second_fonts, layout_options(300.0, 16.0)?)?;
    ensure_ne!(first_id, second_id);
    ensure_eq!(first, second);
    ensure!(first.font(&first_id).is_some());
    ensure!(first.font(&second_id).is_none());
    ensure!(second.font(&first_id).is_none());
    ensure!(second.font(&second_id).is_some());
    Ok(())
}

#[test]
fn public_configuration_and_font_metadata_are_observable() -> Result<(), Box<dyn Error>> {
    ensure_eq!(FontStyle::NORMAL.slant(), FontSlant::Normal);
    let mut fonts = FontLibrary::new();
    ensure!(fonts.is_empty());
    ensure_eq!(fonts.len(), 0);
    ensure!(fonts.primary().is_none());
    let style = FontStyle::new(550, 90, FontSlant::Italic);
    ensure_eq!(
        (style.weight(), style.width(), style.slant()),
        (550, 90, FontSlant::Italic)
    );
    let primary = fonts.register_face(
        bytes(font_test_data::NOTO_SANS_JP_CFF),
        jlreq::FontFaceOptions::new("Primary", style).with_index(0),
    )?;
    let secondary = fonts.register_face(
        bytes(font_test_data::TINOS_SUBSET),
        jlreq::FontFaceOptions::new("Secondary", FontStyle::new(400, 100, FontSlant::Oblique))
            .with_index(0),
    )?;
    ensure!(!fonts.is_empty());
    ensure_eq!(fonts.len(), 2);
    ensure_eq!(fonts.primary(), Some(&primary));
    fonts.set_primary(&secondary)?;
    fonts.set_fallback_order([&secondary, &secondary, &primary])?;
    let resource = fonts
        .get(&primary)
        .ok_or_else(|| std::io::Error::other("registered font disappeared"))?;
    ensure_eq!(resource.id(), &primary);
    ensure_eq!(resource.face_index(), 0);
    ensure_eq!(resource.family(), "Primary");
    ensure_eq!(resource.style(), style);
    ensure_eq!(resource.bytes(), font_test_data::NOTO_SANS_JP_CFF);
    ensure_ne!(format!("{resource:?} {fonts:?}"), "");
    check_foreign_font_ids(&mut fonts)?;

    #[cfg(feature = "system-fonts")]
    ensure_eq!(
        expected_layout_error(
            fonts.register_system_family(
                "jlreq-family-that-cannot-exist-7f721b83",
                FontStyle::NORMAL,
            )
        )?
        .code(),
        "font.system-family-not-found"
    );
    Ok(())
}

fn check_foreign_font_ids(fonts: &mut FontLibrary) -> Result<(), FixtureError> {
    let mut foreign = FontLibrary::new();
    let in_bounds = foreign.register_font(bytes(font_test_data::TINOS_SUBSET))?;
    foreign.register_font(bytes(font_test_data::TINOS_SUBSET))?;
    let unknown = foreign.register_font(bytes(font_test_data::TINOS_SUBSET))?;

    ensure!(fonts.get(&unknown).is_none());
    ensure!(fonts.get(&in_bounds).is_none());
    for id in [&unknown, &in_bounds] {
        ensure_eq!(
            expected_layout_error(fonts.set_primary(id))?.code(),
            "font.unknown-id"
        );
        ensure_eq!(
            expected_layout_error(fonts.set_fallback_order([id]))?.code(),
            "font.unknown-id"
        );
    }
    let layout = jlreq::layout("A", fonts, layout_options(160.0, 16.0)?)?;
    ensure!(layout.font(&in_bounds).is_none());
    let retained = layout
        .fonts()
        .first()
        .ok_or_else(|| FixtureError::Mismatch("layout of A retained no font".into()))?
        .id();
    ensure!(layout.font(retained).is_some());
    Ok(())
}

#[test]
fn corrupted_font_bytes_never_panic_and_never_yield_partial_results() -> Result<(), Box<dyn Error>>
{
    let pristine = font_test_data::NOTO_SANS_JP_CFF;
    let options = layout_options(120.0, 12.0)?;

    for length in 0..=pristine.len() {
        let mut fonts = FontLibrary::new();
        let Ok(_) = fonts.register_font(bytes_of(&pristine[..length])) else {
            continue;
        };
        if length % 137 == 0 {
            match jlreq::layout("AB", &fonts, options.clone()) {
                Ok(layout) => {
                    ensure_eq!(layout.source(), "AB");
                    ensure_eq!(
                        layout.lines().first().map(jlreq::TextLine::range),
                        Some(0..2)
                    );
                    ensure!(layout.glyphs().count() < 1_000);
                },
                Err(error) => ensure!(!error.code().is_empty()),
            }
        }
    }

    for index in 0..pristine.len().min(2_200) {
        let mut corrupted = pristine.to_vec();
        corrupted[index] ^= 0xff;
        let mut fonts = FontLibrary::new();
        let Ok(id) = fonts.register_font(bytes_of(&corrupted)) else {
            continue;
        };
        let resource = fonts.get(&id).ok_or("registered font is readable")?;
        ensure_eq!(resource.id(), &id);
        ensure!(resource.family().len() <= corrupted.len());
        if let Some(metrics) = resource.metrics() {
            ensure!(metrics.ascent().is_finite() && metrics.descent().is_finite());
        }
    }
    Ok(())
}

fn bytes_of(data: &[u8]) -> Arc<[u8]> {
    Arc::from(data.to_vec())
}

#[test]
fn every_resource_limit_fails_exactly_below_its_observed_demand() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let text = "AB CD\nMN PZ";
    let base = layout_options(160.0, 16.0)?;
    let mut engine = LayoutEngine::new();

    let font_bytes: usize = fonts.fonts().iter().map(|font| font.bytes().len()).sum();
    let countable = [
        ("limit.input-bytes", text.len(), {
            let make: fn(ResourceLimits, usize) -> ResourceLimits =
                ResourceLimits::with_max_input_bytes;
            make
        }),
        ("limit.fonts", fonts.len(), ResourceLimits::with_max_fonts),
        (
            "limit.font-bytes",
            font_bytes,
            ResourceLimits::with_max_font_bytes,
        ),
        ("limit.paragraphs", 2, ResourceLimits::with_max_paragraphs),
    ];
    for (code, demand, apply) in countable {
        let exact = base
            .clone()
            .with_limits(apply(ResourceLimits::default(), demand));
        engine.layout(text, &fonts, exact)?;
        let starved = base
            .clone()
            .with_limits(apply(ResourceLimits::default(), demand - 1));
        let error = expected_layout_error(engine.layout(text, &fonts, starved))?;
        ensure_eq!(error.code(), code, "one below the {code} demand");
    }

    check_searchable_budgets(&mut engine, &fonts, &base, text)?;
    engine.layout(text, &fonts, base)?;
    Ok(())
}

fn check_searchable_budgets(
    engine: &mut LayoutEngine,
    fonts: &FontLibrary,
    base: &LayoutOptions,
    text: &str,
) -> Result<(), FixtureError> {
    let searchable = [
        ("limit.runs", {
            let make: fn(ResourceLimits, usize) -> ResourceLimits = ResourceLimits::with_max_runs;
            make
        }),
        ("limit.glyphs", ResourceLimits::with_max_glyphs),
        (
            "limit.core-operations",
            ResourceLimits::with_max_core_operations,
        ),
    ];
    for (code, apply) in searchable {
        let mut low = 0_usize;
        let mut high = 1_000_000_usize;
        let passes = |budget: usize, layout_engine: &mut LayoutEngine| {
            layout_engine
                .layout(
                    text,
                    fonts,
                    base.clone()
                        .with_limits(apply(ResourceLimits::default(), budget)),
                )
                .is_ok()
        };
        ensure!(passes(high, engine), "the ceiling must pass for {code}");
        while high.abs_diff(low) > 1_usize {
            let middle = low.midpoint(high);
            if passes(middle, engine) {
                high = middle;
            } else {
                low = middle;
            }
        }
        let error = expected_layout_error(
            engine.layout(
                text,
                fonts,
                base.clone()
                    .with_limits(apply(ResourceLimits::default(), low)),
            ),
        )?;
        ensure_eq!(error.code(), code, "one below the minimal {code} budget");
        engine.layout(
            text,
            fonts,
            base.clone()
                .with_limits(apply(ResourceLimits::default(), high)),
        )?;
    }

    Ok(())
}

#[test]
fn layouts_are_deterministic_and_partition_their_source() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let text = "AB CD EF\n\nMN PZ";
    let options = layout_options(60.0, 16.0)?
        .with_first_line_indent(4.0)?
        .with_widow(jlreq::Widow::MinimumClusters(2));

    let first = jlreq::layout(text, &fonts, options.clone())?;
    let second = jlreq::layout(text, &fonts, options.clone())?;
    ensure_eq!(first, second);
    let mut engine = LayoutEngine::new();
    let reused_a = engine.layout(text, &fonts, options.clone())?;
    let reused_b = engine.layout(text, &fonts, options)?;
    ensure_eq!(first, reused_a);
    ensure_eq!(reused_a, reused_b);
    ensure_eq!(jlreq::layout(text, &fonts, first.options().clone())?, first);

    let mut cursor = 0;
    for line in first.lines() {
        let range = line.range();
        ensure!(range.start >= cursor, "line ranges are ordered");
        ensure!(
            text.get(cursor..range.start)
                .ok_or("invalid gap between lines")?
                .chars()
                .all(|character| matches!(character, '\n' | '\r' | '\u{2028}' | '\u{2029}')),
            "only paragraph separators fall between lines"
        );
        for glyph in line.glyphs() {
            if glyph.annotation().is_none() {
                let source = glyph.source_range();
                ensure!(source.start >= range.start && source.end <= range.end);
            }
        }
        cursor = range.end;
    }
    ensure!(
        text.get(cursor..)
            .ok_or("invalid last line boundary")?
            .chars()
            .all(|character| matches!(character, '\n' | '\r' | '\u{2028}' | '\u{2029}'))
    );
    Ok(())
}

#[test]
fn lines_carry_indices_paragraph_membership_and_offset_lookup() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;

    let text = "AB CD EF\n\nMN";
    let layout = jlreq::layout(text, &fonts, layout_options(60.0, 16.0)?)?;
    let lines = layout.lines();
    ensure_eq!(lines.len(), 4);
    for (expected_index, line) in lines.iter().enumerate() {
        ensure_eq!(line.index(), expected_index);
    }
    ensure_eq!(lines[0].paragraph_index(), 0);
    ensure_eq!(lines[1].paragraph_index(), 0);
    ensure_eq!(lines[2].paragraph_index(), 1);
    ensure_eq!(lines[3].paragraph_index(), 2);
    ensure!(lines[0].is_first_in_paragraph());
    ensure!(!lines[0].is_last_in_paragraph());
    ensure!(!lines[1].is_first_in_paragraph());
    ensure!(lines[1].is_last_in_paragraph());
    ensure!(lines[2].is_first_in_paragraph() && lines[2].is_last_in_paragraph());
    ensure!(lines[3].is_first_in_paragraph() && lines[3].is_last_in_paragraph());

    check_line_offset_lookup(&layout, text)?;
    Ok(())
}

fn check_line_offset_lookup(layout: &jlreq::TextLayout, text: &str) -> Result<(), FixtureError> {
    let lines = layout.lines();
    let [first, wrapped, blank, _] = lines else {
        return Err(FixtureError::Mismatch(format!(
            "line lookup fixture: observed {} lines, expected four",
            lines.len()
        )));
    };
    ensure_eq!(layout.line_index_at(0), Some(0));
    ensure_eq!(layout.line_index_at(wrapped.range().start), Some(1));
    ensure_eq!(layout.line_index_at(7), Some(1));

    ensure_eq!(first.range().end, wrapped.range().start);
    ensure_eq!(layout.line_index_at(first.range().end), Some(1));

    ensure_eq!(layout.line_index_at(wrapped.range().end), Some(1));

    ensure_eq!(blank.range().len(), 0);
    ensure_eq!(layout.line_index_at(blank.range().start), Some(2));
    ensure_eq!(layout.line_index_at(10), Some(3));

    ensure_eq!(layout.line_index_at(text.len()), Some(3));
    let past_end = text
        .len()
        .checked_add(1)
        .ok_or_else(|| FixtureError::Mismatch(String::from("no offset beyond the fixture")))?;
    ensure_eq!(layout.line_index_at(past_end), None);
    ensure_eq!(layout.line_index_at(usize::MAX), None);

    let mut offset = 0;
    let mut affinity = Affinity::Upstream;
    let mut visited = std::collections::BTreeSet::new();
    while let Some(next) = layout.next_visual_caret(offset, affinity) {
        ensure!(
            visited.insert((offset, affinity == Affinity::Upstream)),
            "the visual walk repeated the caret at {offset} with {affinity:?}"
        );
        ensure!(visited.len().div_ceil(2) <= text.len());
        offset = next.byte_offset();
        affinity = next.affinity();
        ensure!(
            layout.line_index_at(offset).is_some(),
            "caret offset {offset} must belong to a line"
        );
    }
    Ok(())
}

#[test]
fn glyphs_report_their_construct() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let text = "AB CD";
    let mut builder = DocumentBuilder::new(text);
    builder.group_ruby(0..2, "NN")?;
    let document = builder.build()?;
    let layout = jlreq::layout_document(&document, &fonts, layout_options(240.0, 16.0)?)?;

    for glyph in layout.glyphs() {
        let expected = if glyph.source_range().start < 2 {
            Some(0)
        } else {
            None
        };
        ensure_eq!(glyph.construct(), expected);
    }
    ensure!(
        layout
            .glyphs()
            .any(|glyph| glyph.annotation().is_some() && glyph.construct() == Some(0))
    );
    let ruby_range = document.construct(0).ok_or("construct read-back")?.range();
    ensure_eq!(ruby_range, 0..2);

    Ok(())
}

#[test]
fn grapheme_queries_preserve_combining_family_clusters() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let family = "a👨\u{200d}👧b";
    let family_layout = jlreq::layout(family, &fonts, layout_options(240.0, 16.0)?)?;
    ensure_eq!(family_layout.next_grapheme_boundary(0), Some(1));
    ensure_eq!(
        family_layout.next_grapheme_boundary(1),
        Some(family.len() - 1)
    );
    ensure_eq!(
        family_layout.next_grapheme_boundary(family.len() - 1),
        Some(family.len())
    );
    ensure_eq!(family_layout.next_grapheme_boundary(family.len()), None);
    ensure_eq!(
        family_layout.prev_grapheme_boundary(family.len()),
        Some(family.len() - 1)
    );
    ensure_eq!(
        family_layout.prev_grapheme_boundary(family.len() - 1),
        Some(1)
    );
    ensure_eq!(family_layout.prev_grapheme_boundary(1), Some(0));
    ensure_eq!(family_layout.prev_grapheme_boundary(0), None);

    Ok(())
}

#[test]
fn word_and_sentence_queries_preserve_source_ranges() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let text = "AB CD";
    let mut builder = DocumentBuilder::new(text);
    builder.group_ruby(0..2, "NN")?;
    let document = builder.build()?;
    let layout = jlreq::layout_document(&document, &fonts, layout_options(240.0, 16.0)?)?;

    ensure_eq!(layout.word_range_at(0), Some(0..2));
    ensure_eq!(layout.word_range_at(1), Some(0..2));
    ensure_eq!(layout.word_range_at(2), Some(2..3));
    ensure_eq!(layout.word_range_at(3), Some(3..5));
    ensure_eq!(layout.word_range_at(text.len()), None);
    let japanese = "これは日本語です。次の文。";
    let japanese_layout = jlreq::layout(japanese, &fonts, layout_options(640.0, 16.0)?)?;
    let kanji_offset = japanese.find("日本語").ok_or("substring")?;
    let word = japanese_layout
        .word_range_at(kanji_offset)
        .ok_or("word segment")?;
    ensure!(word.start <= kanji_offset && word.end > kanji_offset);
    ensure!(japanese.is_char_boundary(word.start) && japanese.is_char_boundary(word.end));
    let first_sentence = japanese_layout.sentence_range_at(0).ok_or("sentence")?;
    let terminator_end = japanese.find('。').ok_or("terminator")? + "。".len();
    ensure_eq!(first_sentence, 0..terminator_end);
    let second_sentence = japanese_layout
        .sentence_range_at(terminator_end)
        .ok_or("sentence")?;
    ensure_eq!(second_sentence.start, terminator_end);
    Ok(())
}
#[test]
fn visual_caret_motion_walks_lines_and_crosses_them() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let text = "AB CD EF";
    let layout = jlreq::layout(text, &fonts, layout_options(60.0, 16.0)?)?;
    ensure!(layout.lines().len() > 1);
    let caret_x =
        |offset: usize, affinity: Affinity| layout.caret_rect(offset, affinity).map(Rect::x_26_6);

    let mut offset = 0;
    let mut affinity = Affinity::Upstream;
    let mut previous_x = caret_x(offset, affinity).ok_or("start caret")?;
    let mut hops = 0;
    let mut crossed_line = false;
    while let Some(next) = layout.next_visual_caret(offset, affinity) {
        hops += 1;
        ensure!(hops < 32, "visual walk must terminate");
        let next_x = caret_x(next.byte_offset(), next.affinity()).ok_or("caret")?;
        if layout.line_index_at(next.byte_offset()) == layout.line_index_at(offset) && !crossed_line
        {
            ensure!(next_x > previous_x, "same-line motion moves inline-forward");
        } else {
            crossed_line = true;
        }
        offset = next.byte_offset();
        affinity = next.affinity();
        previous_x = next_x;
    }
    ensure!(crossed_line, "the walk reaches the second line");
    ensure!(hops >= 4);

    let mut back_offset = offset;
    let mut back_affinity = affinity;
    let mut back_hops = 0;
    while let Some(previous) = layout.prev_visual_caret(back_offset, back_affinity) {
        back_hops += 1;
        ensure!(back_hops < 32, "backward walk must terminate");
        back_offset = previous.byte_offset();
        back_affinity = previous.affinity();
    }
    ensure_eq!(back_offset, 0);

    let second_line_start = layout.lines()[1].range().start;
    let up = layout
        .caret_previous_line(second_line_start, Affinity::Upstream)
        .ok_or("previous line caret")?;
    ensure_eq!(layout.line_index_at(up.byte_offset()), Some(0));
    let down = layout
        .caret_next_line(up.byte_offset(), up.affinity())
        .ok_or("next line caret")?;
    ensure_eq!(layout.line_index_at(down.byte_offset()), Some(1));
    ensure_eq!(
        layout.caret_previous_line(0, Affinity::Upstream),
        None,
        "the first line has no previous line"
    );

    let exact = layout.selection_rects(1..text.len());
    let filled = layout.selection_rects_filled(1..text.len());
    ensure_eq!(filled.len(), 2);
    let exact_first_width: i32 = exact
        .iter()
        .filter(|rect| rect.y_26_6() == filled[0].y_26_6())
        .map(|rect| rect.width_26_6())
        .sum();
    ensure!(filled[0].width_26_6() >= exact_first_width);
    let line_trailing = {
        let bounds = layout.lines()[0].bounds();
        bounds.x_26_6() + bounds.width_26_6()
    };
    ensure_eq!(
        filled[0].x_26_6() + filled[0].width_26_6(),
        line_trailing,
        "the first selected line fills to its trailing edge"
    );
    ensure_eq!(layout.selection_rects_filled(0..0), []);
    Ok(())
}

#[test]
fn discretionary_breaks_roles_and_frames_are_authorable() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;

    {
        let text = "AB CD EF";
        let narrow = layout_options(60.0, 16.0)?;
        let natural = jlreq::layout(text, &fonts, narrow.clone())?;
        ensure!(natural.lines().len() > 1);
        let mut suggested = DocumentBuilder::new(text);
        suggested.discretionary_break(4)?;
        let document = suggested.build()?;
        ensure_eq!(document.discretionary_breaks(), [4]);
        let laid_out = jlreq::layout_document(&document, &fonts, narrow)?;
        ensure!(laid_out.lines().len() > 1);
        ensure_eq!(laid_out.source(), text);

        let mut conflicted = DocumentBuilder::new(text);
        conflicted.discretionary_break(3)?;
        conflicted.prohibit_break(3)?;
        ensure_eq!(
            expected_layout_error(conflicted.build())?.code(),
            "document.conflicting-break"
        );
    }

    {
        let text = "3.4 A!";
        let mut builder = DocumentBuilder::new(text);
        builder.span(1..2, SpanStyle::plain().with_role(TextRole::DecimalPoint))?;
        builder.span(5..6, SpanStyle::plain().with_role(TextRole::Plain))?;
        builder.span(
            0..1,
            SpanStyle::plain().with_frame(jlreq::MetricsFrame::FullEm),
        )?;
        let document = builder.build()?;
        let spans: Vec<_> = document.spans().collect();
        ensure_eq!(spans[1].1.role(), TextRole::DecimalPoint);
        ensure_eq!(spans[0].1.frame(), jlreq::MetricsFrame::FullEm);
        ensure_eq!(
            spans[2].1.frame(),
            jlreq::MetricsFrame::Auto,
            "unset frames stay on the heuristic"
        );
        let layout = jlreq::layout_document(&document, &fonts, layout_options(240.0, 16.0)?)?;
        ensure!(layout.glyphs().count() > 0);
    }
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
    let lines_in = |layout: &jlreq::TextLayout, range: &Range<usize>| {
        layout
            .lines()
            .iter()
            .filter(|line| line.range().start >= range.start && line.range().end <= range.end)
            .count()
    };
    ensure_eq!(lines_in(&narrow, &first_paragraph), 1);
    ensure!(lines_in(&narrow, &second_paragraph) > 1);

    let plain = jlreq::layout_document(&DocumentBuilder::new(text).build()?, &fonts, base.clone())?;
    let mut indented = DocumentBuilder::new(text);
    indented.paragraph_style(
        second_paragraph.clone(),
        jlreq::ParagraphStyle::new().with_first_line_indent(16.0)?,
    )?;
    let indented = jlreq::layout_document(&indented.build()?, &fonts, base.clone())?;
    let first_glyph_x = |layout: &jlreq::TextLayout, offset: usize| {
        layout
            .glyphs()
            .find(|glyph| glyph.source_range().start == offset)
            .map(|glyph| glyph.origin().x_26_6())
    };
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
fn blank_paragraphs_keep_alignment_and_indent() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let base = layout_options(240.0, 16.0)?;
    let blank = "ああ\n\nいい";
    let plain_blank =
        jlreq::layout_document(&DocumentBuilder::new(blank).build()?, &fonts, base.clone())?;
    ensure_eq!(plain_blank.lines()[1].range().len(), 0);
    ensure_eq!(plain_blank.lines()[1].origin().x_26_6(), 0);
    for (alignment, expected_26_6) in [
        (Alignment::End, 240 * 64),
        (Alignment::Center, 120 * 64),
        (Alignment::Start, 0),
    ] {
        let mut aligned = DocumentBuilder::new(blank);
        aligned.paragraph_style(
            0..blank.len(),
            jlreq::ParagraphStyle::new().with_alignment(alignment),
        )?;
        let layout = jlreq::layout_document(&aligned.build()?, &fonts, base.clone())?;
        let empty = &layout.lines()[1];
        ensure_eq!(empty.range().len(), 0);
        ensure_eq!(
            empty.origin().x_26_6(),
            expected_26_6,
            "blank paragraph under {alignment:?}"
        );
        let caret = layout
            .caret_rect(empty.range().start, Affinity::Downstream)
            .ok_or("the blank paragraph holds a caret")?;
        ensure_eq!(
            caret.x_26_6(),
            empty.origin().x_26_6(),
            "the caret follows the empty line's own origin"
        );
    }
    let mut indented_blank = DocumentBuilder::new(blank);
    indented_blank.paragraph_style(
        0..blank.len(),
        jlreq::ParagraphStyle::new().with_first_line_indent(16.0)?,
    )?;
    let layout = jlreq::layout_document(&indented_blank.build()?, &fonts, base)?;
    ensure_eq!(layout.lines()[1].origin().x_26_6(), 16 * 64);

    Ok(())
}
#[test]
fn script_positions_place_annotations_on_opposite_block_sides() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let build = |position: ScriptPosition, mode: WritingMode| -> Result<_, LayoutError> {
        let mut builder = DocumentBuilder::new("AB");
        builder.script(0..1, "N", position)?;
        jlreq::layout_document(
            &builder.build()?,
            &fonts,
            layout_options(240.0, 16.0)?.with_writing_mode(mode),
        )
    };

    let annotation_extremes = |layout: &jlreq::TextLayout, vertical: bool| {
        let mut base: Option<i32> = None;
        let mut annotation: Option<i32> = None;
        for glyph in layout.glyphs() {
            let value = if vertical {
                glyph.origin().x_26_6()
            } else {
                glyph.origin().y_26_6()
            };
            if glyph.annotation().is_some() {
                annotation = Some(annotation.map_or(value, |kept| kept.max(value)));
            } else {
                base = Some(base.map_or(value, |kept| kept.max(value)));
            }
        }
        (base, annotation)
    };

    let superscript = build(ScriptPosition::Superscript, WritingMode::HorizontalTb)?;
    let subscript = build(ScriptPosition::Subscript, WritingMode::HorizontalTb)?;
    ensure_ne!(superscript, subscript);
    let (raised_base_y, above_y) = annotation_extremes(&superscript, false);
    let (lowered_base_y, below_y) = annotation_extremes(&subscript, false);
    ensure!(above_y.ok_or("no superscript glyph")? < raised_base_y.ok_or("no base glyph")?);
    ensure!(below_y.ok_or("no subscript glyph")? > lowered_base_y.ok_or("no base glyph")?);

    let vertical_raised = build(ScriptPosition::Superscript, WritingMode::VerticalRl)?;
    let vertical_lowered = build(ScriptPosition::Subscript, WritingMode::VerticalRl)?;
    ensure_ne!(vertical_raised, vertical_lowered);
    let (raised_base_x, right_x) = annotation_extremes(&vertical_raised, true);
    let (lowered_base_x, left_x) = annotation_extremes(&vertical_lowered, true);
    ensure!(right_x.ok_or("no superscript glyph")? > raised_base_x.ok_or("no base glyph")?);
    ensure!(left_x.ok_or("no subscript glyph")? < lowered_base_x.ok_or("no base glyph")?);
    Ok(())
}

/// A discretionary split preserves the kerning of PZ during shaping.
#[test]
fn furiwake_splits_follow_each_construct_and_paragraph() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    for text in ["AB MN PZ", "AB\nMN PZ", "AB MN\nPZ"] {
        for reverse in [false, true] {
            let mut builder = DocumentBuilder::new(text);
            let mut declarations = [0..2, 3..5, 6..8];
            if reverse {
                declarations.reverse();
            }
            for range in declarations {
                if range.start == 0 {
                    builder.formula(range)?;
                } else {
                    builder.furiwake(range, 2, 1.0)?;
                }
            }
            let auto = builder.build()?;
            builder.mandatory_break(4)?;
            let mixed = builder.build()?;
            builder.discretionary_break(7)?;
            let manual = builder.build()?;
            for mode in WritingMode::ALL {
                let options = layout_options(240.0, 16.0)?.with_writing_mode(mode);
                let reference = jlreq::layout_document(&manual, &fonts, options.clone())?;
                ensure!(reference.glyphs().count() > 0);
                for document in [&auto, &mixed] {
                    let layout = jlreq::layout_document(document, &fonts, options.clone())?;
                    ensure_eq!(layout, reference, "{text:?} {reverse} {mode:?}");
                }
            }
        }
    }
    Ok(())
}

#[test]
fn furiwake_without_manual_breaks_balances_clusters_across_columns() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let options = layout_options(240.0, 16.0)?;

    let mut quickstart = DocumentBuilder::new("AB MN PZ");
    quickstart.furiwake(3..5, 2, 1.0)?;
    let auto = jlreq::layout_document(&quickstart.build()?, &fonts, options.clone())?;
    ensure!(auto.glyphs().count() > 0);

    let mut manual = DocumentBuilder::new("AB MN PZ");
    manual.furiwake(3..5, 2, 1.0)?;
    manual.mandatory_break(4)?;
    let manual = jlreq::layout_document(&manual.build()?, &fonts, options.clone())?;
    ensure_eq!(auto, manual);

    let mut auto_six = DocumentBuilder::new("ABCMNP");
    auto_six.furiwake(0..6, 3, 0.5)?;
    let auto_six = jlreq::layout_document(&auto_six.build()?, &fonts, options.clone())?;
    let mut manual_six = DocumentBuilder::new("ABCMNP");
    manual_six.furiwake(0..6, 3, 0.5)?;
    manual_six.mandatory_break(2)?;
    manual_six.mandatory_break(4)?;
    let manual_six = jlreq::layout_document(&manual_six.build()?, &fonts, options.clone())?;
    ensure_eq!(auto_six, manual_six);

    let mut auto_five = DocumentBuilder::new("ABCMN");
    auto_five.furiwake(0..5, 2, 0.0)?;
    let auto_five = jlreq::layout_document(&auto_five.build()?, &fonts, options.clone())?;
    let mut manual_five = DocumentBuilder::new("ABCMN");
    manual_five.furiwake(0..5, 2, 0.0)?;
    manual_five.mandatory_break(3)?;
    let manual_five = jlreq::layout_document(&manual_five.build()?, &fonts, options.clone())?;
    ensure_eq!(auto_five, manual_five);
    let mut unbalanced = DocumentBuilder::new("ABCMN");
    unbalanced.furiwake(0..5, 2, 0.0)?;
    unbalanced.mandatory_break(2)?;
    let unbalanced = jlreq::layout_document(&unbalanced.build()?, &fonts, options.clone())?;
    ensure_ne!(auto_five, unbalanced);

    {
        let mut tiny = DocumentBuilder::new("AB");
        tiny.furiwake(0..1, 2, 0.0)?;
        let error = expected_layout_error(jlreq::layout_document(
            &tiny.build()?,
            &fonts,
            options.clone(),
        ))?;
        ensure_eq!(error.code(), "input.furiwake-empty-subline");
    }

    {
        let mut partial = DocumentBuilder::new("ABCMNP");
        partial.furiwake(0..6, 3, 0.0)?;
        partial.mandatory_break(2)?;
        let error =
            expected_layout_error(jlreq::layout_document(&partial.build()?, &fonts, options))?;
        ensure_eq!(error.code(), "input.furiwake-split-count");
    }
    Ok(())
}

#[test]
fn derived_families_match_spans_and_unknown_families_are_diagnosed() -> Result<(), Box<dyn Error>> {
    let mut fonts = FontLibrary::new();
    let noto = fonts.register_font(bytes(font_test_data::NOTO_SANS_JP_CFF))?;
    let tinos = fonts.register_face(
        bytes(font_test_data::TINOS_SUBSET),
        jlreq::FontFaceOptions::new("Tinos", FontStyle::NORMAL).with_index(0),
    )?;
    fonts.set_primary(&tinos)?;
    ensure_eq!(
        fonts.get(&noto).map(jlreq::FontResource::family),
        Some("Noto Sans CJK JP")
    );

    let text = "ABC";
    let mut builder = DocumentBuilder::new(text);
    builder.span(0..3, SpanStyle::plain().with_family("noto sans cjk jp"))?;
    let matched = jlreq::layout_document(&builder.build()?, &fonts, layout_options(240.0, 16.0)?)?;
    ensure!(matched.glyphs().count() > 0);
    ensure!(matched.glyphs().all(|glyph| glyph.font_id() == &noto));
    ensure!(
        matched
            .diagnostics()
            .iter()
            .all(|diagnostic| diagnostic.code() != "font.unknown-family")
    );

    let mut diagnosed_builder = DocumentBuilder::new(text);
    diagnosed_builder.span(0..1, SpanStyle::plain().with_family("Absent Family"))?;
    diagnosed_builder.span(1..2, SpanStyle::plain().with_family("Absent Family"))?;
    diagnosed_builder.span(
        2..3,
        SpanStyle::plain()
            .with_family("Second Ghost")
            .with_family("Tinos"),
    )?;
    let diagnosed = jlreq::layout_document(
        &diagnosed_builder.build()?,
        &fonts,
        layout_options(240.0, 16.0)?,
    )?;
    ensure!(diagnosed.glyphs().count() > 0);
    let unknown_family: Vec<_> = diagnosed
        .diagnostics()
        .iter()
        .filter(|diagnostic| diagnostic.code() == "font.unknown-family")
        .collect();
    ensure_eq!(unknown_family.len(), 2);
    ensure_eq!(unknown_family[0].range(), Some(0..1));
    ensure_eq!(unknown_family[0].severity(), Severity::Warning);
    ensure_eq!(unknown_family[1].range(), Some(2..3));

    let resource = matched
        .font(&noto)
        .ok_or_else(|| std::io::Error::other("the matched face was not retained"))?;
    let metrics = resource
        .metrics()
        .ok_or_else(|| std::io::Error::other("the fixture font carries metrics tables"))?;
    ensure!(metrics.ascent() > 0.0);
    ensure!(metrics.descent() < 0.0);
    ensure!(metrics.underline_thickness().is_some());
    Ok(())
}

#[test]
fn opentype_values_validate_and_quantize() -> Result<(), Box<dyn Error>> {
    let tag = OpenTypeTag::try_new("kern")?;
    ensure_eq!(tag.bytes(), *b"kern");
    ensure_eq!(OpenTypeTag::try_new("abc ")?.bytes(), *b"abc ");
    expected_layout_error(OpenTypeTag::try_new("bad"))?;
    expected_layout_error(OpenTypeTag::try_new("a bc"))?;
    expected_layout_error(OpenTypeTag::try_new(" abc"))?;
    expected_layout_error(OpenTypeTag::try_new("a\ncd"))?;
    let feature = OpenTypeFeature::new(tag, 7);
    ensure_eq!((feature.tag(), feature.value()), (tag, 7));
    let variation = FontVariation::try_new(OpenTypeTag::try_new("wght")?, 650.125)?;
    ensure_eq!(variation.tag().bytes(), *b"wght");
    ensure!((variation.value() - 650.125).abs() < f32::EPSILON);
    expected_layout_error(FontVariation::try_new(tag, f32::NAN))?;

    Ok(())
}

#[test]
fn resource_limit_accessors_preserve_every_budget() -> Result<(), Box<dyn Error>> {
    let limits = ResourceLimits::default()
        .with_max_input_bytes(11)
        .with_max_fonts(12)
        .with_max_font_bytes(13)
        .with_max_paragraphs(14)
        .with_max_runs(15)
        .with_max_glyphs(16)
        .with_max_constructs(17)
        .with_max_core_operations(18);
    ensure_eq!(
        (
            limits.max_input_bytes(),
            limits.max_fonts(),
            limits.max_font_bytes(),
            limits.max_paragraphs(),
            limits.max_runs(),
            limits.max_glyphs(),
            limits.max_constructs(),
            limits.max_core_operations(),
        ),
        (11, 12, 13, 14, 15, 16, 17, 18)
    );

    Ok(())
}

#[test]
fn layout_options_validate_quantize_and_reach_layout() -> Result<(), Box<dyn Error>> {
    let tag = OpenTypeTag::try_new("kern")?;
    let feature = OpenTypeFeature::new(tag, 7);
    let variation = FontVariation::try_new(OpenTypeTag::try_new("wght")?, 650.125)?;
    let limits = ResourceLimits::default()
        .with_max_input_bytes(11)
        .with_max_fonts(12)
        .with_max_font_bytes(13)
        .with_max_paragraphs(14)
        .with_max_runs(15)
        .with_max_glyphs(16)
        .with_max_constructs(17)
        .with_max_core_operations(18);
    let options = layout_options(100.125, 16.25)?
        .with_writing_mode(WritingMode::HorizontalTb)
        .with_alignment(Alignment::Center)
        .with_style(jlreq::Style::book_2020())
        .with_language("ja-JP")?
        .with_base_direction(BaseDirection::LeftToRight)
        .with_line_gap(2.5)?
        .with_tab_width(8)?
        .with_feature(feature)
        .with_variation(variation)
        .with_limits(limits);
    check_lengths(&options)?;
    ensure_eq!(options.writing_mode(), WritingMode::HorizontalTb);
    ensure_eq!(options.alignment(), Alignment::Center);
    ensure_eq!(options.style(), &jlreq::Style::book_2020());
    ensure_eq!(options.language(), "ja-JP");
    ensure_eq!(options.base_direction(), BaseDirection::LeftToRight);
    ensure!((options.line_gap() - 2.5).abs() < f32::EPSILON);
    ensure_eq!(options.tab_width(), 8);
    ensure_eq!(options.features(), [feature]);
    ensure_eq!(options.variations(), [variation]);
    ensure_eq!(options.limits(), limits);

    let replaced = options
        .clone()
        .with_features([feature, feature])
        .with_variations([variation]);
    ensure_eq!(replaced.features(), [feature, feature]);
    ensure_eq!(replaced.variations(), [variation]);
    let cleared = replaced.with_features([]).with_variations([]);
    ensure_eq!(cleared.features(), []);
    ensure_eq!(cleared.variations(), []);
    let options = options.with_limits(ResourceLimits::default());
    ensure_eq!(options.limits(), ResourceLimits::default());
    expected_layout_error(layout_options(100.0, 16.0)?.with_language(""))?;
    expected_layout_error(layout_options(100.0, 16.0)?.with_language("ja_JP"))?;
    expected_layout_error(layout_options(100.0, 16.0)?.with_line_gap(-1.0))?;
    expected_layout_error(layout_options(100.0, 16.0)?.with_tab_width(0))?;

    check_alignment_and_direction(&options)?;
    Ok(())
}

fn check_lengths(options: &LayoutOptions) -> Result<(), FixtureError> {
    ensure_eq!(options.line_extent().value_26_6(), 6_408);
    ensure_eq!(options.font_size().value_26_6(), 1_040);
    Ok(())
}

fn check_alignment_and_direction(options: &LayoutOptions) -> Result<(), FixtureError> {
    let (fonts, _, _) = fixture_fonts()?;
    for alignment in Alignment::ALL {
        let layout = jlreq::layout("ABC", &fonts, options.clone().with_alignment(alignment))?;
        ensure_ne!(layout.lines(), []);
    }
    for direction in [BaseDirection::LeftToRight, BaseDirection::RightToLeft] {
        let layout = jlreq::layout(
            "A مرحبا",
            &fonts,
            options.clone().with_base_direction(direction),
        )?;
        ensure_ne!(layout.lines(), []);
    }
    Ok(())
}

#[test]
fn span_roles_and_document_validation_are_typed() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let text = "ABCDEF";
    let feature = OpenTypeFeature::new(OpenTypeTag::try_new("liga")?, 0);
    let variation = FontVariation::try_new(OpenTypeTag::try_new("wght")?, 500.0)?;
    let roles = [
        TextRole::Text,
        TextRole::GroupedNumeral,
        TextRole::UnitSymbol,
        TextRole::QuantitySymbol,
        TextRole::Formula,
        TextRole::WarichuBracket,
    ];
    let mut builder = DocumentBuilder::new(text);
    for (index, role) in roles.into_iter().enumerate() {
        let mut style = SpanStyle::plain().with_role(role);
        if index == 0 {
            style = style
                .with_family("Noto Sans JP")
                .with_font_style(FontStyle::new(500, 100, FontSlant::Normal))
                .with_font_size(FontSize::try_new(17.0)?)
                .with_language("ja")?
                .with_feature(feature)
                .with_variation(variation);
        }
        builder.span(index..index + 1, style)?;
    }
    builder.mandatory_break(2)?;
    builder.prohibit_break(3)?;
    let document = builder.build()?;
    ensure_eq!(document.text(), text);
    let layout = jlreq::layout_document(&document, &fonts, layout_options(200.0, 16.0)?)?;
    ensure_ne!(layout.lines(), []);
    expected_layout_error(FontSize::try_new(0.0))?;
    expected_layout_error(SpanStyle::plain().with_language("ja_JP"))?;

    let mut invalid = DocumentBuilder::new("éA");
    ensure_eq!(
        expected_layout_error(invalid.span(1..2, SpanStyle::plain()))?.code(),
        "document.invalid-span-range"
    );
    invalid.span(0..2, SpanStyle::plain())?;
    ensure_eq!(
        expected_layout_error(invalid.span(0..3, SpanStyle::plain()))?.code(),
        "document.overlapping-spans"
    );
    ensure_eq!(
        expected_layout_error(invalid.mandatory_break(0))?.code(),
        "document.invalid-break"
    );
    ensure_eq!(
        expected_layout_error(invalid.prohibit_break(1))?.code(),
        "document.invalid-break"
    );

    let mut conflicting = DocumentBuilder::new("AB");
    conflicting.mandatory_break(1)?;
    conflicting.prohibit_break(1)?;
    ensure_eq!(
        expected_layout_error(conflicting.build())?.code(),
        "document.conflicting-break"
    );
    Ok(())
}

#[test]
fn ruby_and_construct_validation_preserve_precise_codes() -> Result<(), Box<dyn Error>> {
    let run = RubyRun::new(0..3, 0..3);
    ensure_eq!(run.base(), 0..3);
    ensure_eq!(run.annotation(), 0..3);
    let mut valid = DocumentBuilder::new("漢");
    valid.ruby(
        0..3,
        "字",
        jlreq::RubyOptions::new(RubyKind::Jukugo).with_runs([run]),
    )?;
    ensure_eq!(valid.build()?.construct_count(), 1);

    let mut group = DocumentBuilder::new("AB");
    group.ruby(
        0..2,
        "xy",
        jlreq::RubyOptions::new(RubyKind::Group)
            .with_runs([RubyRun::new(0..1, 0..1), RubyRun::new(1..2, 1..2)]),
    )?;
    ensure_eq!(
        expected_layout_error(group.build())?.code(),
        "document.group-ruby-run-count"
    );
    let mut invalid_run = DocumentBuilder::new("AB");
    invalid_run.ruby(
        0..2,
        "xy",
        jlreq::RubyOptions::new(RubyKind::Jukugo).with_runs([RubyRun::new(1..2, 0..1)]),
    )?;
    ensure_eq!(
        expected_layout_error(invalid_run.build())?.code(),
        "document.invalid-ruby-run"
    );
    let mut incomplete = DocumentBuilder::new("AB");
    incomplete.ruby(
        0..2,
        "xy",
        jlreq::RubyOptions::new(RubyKind::Jukugo).with_runs([RubyRun::new(0..1, 0..1)]),
    )?;
    ensure_eq!(
        expected_layout_error(incomplete.build())?.code(),
        "document.incomplete-ruby-runs"
    );

    let mut invalid = DocumentBuilder::new("AB");
    ensure_eq!(
        expected_layout_error(invalid.formula(0..0))?.code(),
        "document.invalid-construct-range"
    );
    ensure_eq!(
        expected_layout_error(invalid.group_ruby(0..1, ""))?.code(),
        "document.empty-ruby-annotation"
    );
    ensure_eq!(
        expected_layout_error(invalid.reference_mark(0..1, ""))?.code(),
        "document.empty-reference-mark"
    );
    ensure_eq!(
        expected_layout_error(invalid.script(0..1, "", ScriptPosition::Subscript))?.code(),
        "document.empty-script-annotation"
    );
    ensure_eq!(
        expected_layout_error(invalid.furiwake(0..1, 1, 0.0))?.code(),
        "document.invalid-furiwake-columns"
    );
    ensure_eq!(
        expected_layout_error(invalid.jidori(0..1, 0))?.code(),
        "document.invalid-jidori-cells"
    );
    Ok(())
}

#[test]
fn cross_paragraph_grapheme_and_mono_ruby_fail_atomically() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let mut crossing = DocumentBuilder::new("A\nB");
    crossing.group_ruby(0..3, "all")?;
    let crossing = crossing.build()?;
    ensure_eq!(
        expected_layout_error(jlreq::layout_document(
            &crossing,
            &fonts,
            layout_options(200.0, 16.0)?,
        ))?
        .code(),
        "document.construct-crosses-paragraph"
    );

    let mut nested_crossing = DocumentBuilder::new("A\r\nB");
    nested_crossing.group_ruby(1..4, "outer")?;
    nested_crossing.tate_chu_yoko(2..3)?;
    let nested_crossing = nested_crossing.build()?;
    let nested_error = expected_layout_error(jlreq::layout_document(
        &nested_crossing,
        &fonts,
        layout_options(200.0, 16.0)?,
    ))?;
    ensure_eq!(nested_error.code(), "document.construct-crosses-paragraph");
    ensure_eq!(nested_error.range(), Some(1..4));

    let mut split = DocumentBuilder::new("e\u{301}");
    split.span(0..1, SpanStyle::plain())?;
    let split = split.build()?;
    ensure_eq!(
        expected_layout_error(jlreq::layout_document(
            &split,
            &fonts,
            layout_options(200.0, 16.0)?,
        ))?
        .code(),
        "document.span-splits-grapheme"
    );

    let mut mono = DocumentBuilder::new("漢字");
    mono.ruby(0..6, "か", jlreq::RubyOptions::new(RubyKind::Mono))?;
    let mono = mono.build()?;
    ensure_eq!(
        expected_layout_error(jlreq::layout_document(
            &mono,
            &fonts,
            layout_options(200.0, 16.0)?,
        ))?
        .code(),
        "document.mono-ruby-cluster-count"
    );
    Ok(())
}

#[test]
fn every_high_level_resource_limit_has_a_stable_error() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let options = layout_options(100.0, 16.0)?;
    let expected = jlreq::layout("A", &fonts, options.clone())?;
    let mut engine = LayoutEngine::new();
    let cases = [
        (
            ResourceLimits::default().with_max_input_bytes(0),
            Resource::InputBytes,
            "limit.input-bytes",
        ),
        (
            ResourceLimits::default().with_max_fonts(0),
            Resource::Fonts,
            "limit.fonts",
        ),
        (
            ResourceLimits::default().with_max_font_bytes(0),
            Resource::FontBytes,
            "limit.font-bytes",
        ),
        (
            ResourceLimits::default().with_max_paragraphs(0),
            Resource::Paragraphs,
            "limit.paragraphs",
        ),
        (
            ResourceLimits::default().with_max_runs(0),
            Resource::Runs,
            "limit.runs",
        ),
        (
            ResourceLimits::default().with_max_glyphs(0),
            Resource::Glyphs,
            "limit.glyphs",
        ),
        (
            ResourceLimits::default().with_max_core_operations(0),
            Resource::CoreOperations,
            "limit.core-operations",
        ),
    ];
    for (limits, expected_resource, expected_code) in cases {
        let error =
            expected_layout_error(engine.layout("A", &fonts, options.clone().with_limits(limits)))?;
        ensure!(matches!(
            error,
            LayoutError::ResourceLimit { resource, .. } if resource == expected_resource
        ));
        ensure_eq!(error.code(), expected_code);
        ensure_ne!(error.to_string(), "");
        ensure_eq!(
            engine.layout("A", &fonts, options.clone())?,
            expected,
            "recovery after {expected_code}"
        );
    }

    let mut builder = DocumentBuilder::new("A");
    builder.formula(0..1)?;
    let document = builder.build()?;
    let error = expected_layout_error(
        engine.layout_document(
            &document,
            &fonts,
            options
                .clone()
                .with_limits(ResourceLimits::default().with_max_constructs(0)),
        ),
    )?;
    ensure!(matches!(
        error,
        LayoutError::ResourceLimit {
            resource: Resource::Constructs,
            ..
        }
    ));
    ensure_eq!(error.code(), "limit.constructs");
    ensure_eq!(engine.layout("A", &fonts, options)?, expected);
    Ok(())
}

#[test]
fn error_codes_ranges_displays_and_sources_are_stable() -> Result<(), Box<dyn Error>> {
    let invalid_font = expected_layout_error(FontLibrary::new().register_font([0_u8; 8]))?;
    let no_fonts = expected_layout_error(jlreq::layout(
        "A",
        &FontLibrary::new(),
        layout_options(100.0, 16.0)?,
    ))?;
    let invalid_option = expected_layout_error(layout_options(-1.0, 16.0))?;
    let mut invalid_document = DocumentBuilder::new("A");
    let invalid_document = expected_layout_error(invalid_document.group_ruby(0..1, ""))?;
    let core_input =
        expected_layout_error(jlreq::core::Size::square(0).map_err(LayoutError::from))?;

    let shaped = jlreq::core::ShapedText::new(
        "A",
        jlreq::core::Size::square(1_000)?,
        jlreq::core::Frame::FullEm,
        [jlreq::core::Cluster::new(
            0..1,
            jlreq_core::InlineExtent::from_units(1_000),
        )],
    )?;
    let paragraph =
        jlreq::core::Paragraph::builder(shaped, jlreq_core::InlineExtent::from_units(1_000))
            .build()?;
    let mut composer = jlreq::core::Composer::with_limits(
        jlreq::core::CompositionLimits::default().with_max_clusters(0),
    );
    let core_composition = expected_layout_error(
        composer
            .compose(&paragraph, &jlreq::core::Style::default())
            .map_err(LayoutError::from),
    )?;
    for (error, range, has_source) in [
        (invalid_font, None, false),
        (no_fonts, None, false),
        (invalid_option, None, false),
        (invalid_document, Some(0..1), false),
        (core_input, None, true),
        (core_composition, None, true),
    ] {
        ensure_ne!(error.code(), "");
        ensure_eq!(error.range(), range);
        ensure_ne!(error.to_string(), "");
        ensure_eq!(error.source().is_some(), has_source);
    }
    Ok(())
}

#[test]
fn point_coordinates_validate_and_quantize() -> Result<(), Box<dyn Error>> {
    let point = Point::try_new(1.25, -2.5)?;
    ensure_eq!((point.x(), point.y()), (1.25, -2.5));
    ensure_eq!(point.x_26_6(), 80);
    ensure_eq!(point.y_26_6(), -160);
    expected_layout_error(Point::try_new(9_000_000.0, 0.0))?;
    expected_layout_error(Point::try_new(0.0, f32::INFINITY))?;

    Ok(())
}

fn check_fixed(raw: i32, value: f32) -> Result<(), FixtureError> {
    ensure_eq!(
        f64::from(raw).to_bits(),
        (f64::from(value) * 64.0).to_bits()
    );
    Ok(())
}

#[test]
fn renderer_geometry_accessors_are_complete() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let mut builder = DocumentBuilder::new("漢 \u{10ffff}");
    builder.group_ruby(0..3, "かん")?;
    let document = builder.build()?;
    let layout = jlreq::layout_document(&document, &fonts, layout_options(160.0, 16.0)?)?;
    ensure_eq!(layout.lines().len(), 1);
    let line = &layout.lines()[0];
    ensure_eq!(line.range(), 0..layout.source().len());
    ensure_eq!(line.writing_mode(), WritingMode::HorizontalTb);
    ensure_eq!(layout.bounds(), Some(line.bounds()));
    ensure_eq!(line.origin().x_26_6(), 0);
    ensure!(line.inline_extent() > 0.0);
    ensure!(line.block_extent() > 0.0);
    ensure!(layout.glyphs().any(|glyph| glyph.glyph_id() != 0));
    ensure_eq!(line.glyphs().len(), layout.glyphs().count());
    ensure!(layout.glyphs().any(|glyph| glyph.annotation().is_some()));
    for glyph in layout.glyphs() {
        ensure!(layout.source().get(glyph.source_range()).is_some());
        let (at, step, shift) = (glyph.origin(), glyph.advance(), glyph.offset());
        ensure_eq!(glyph.draw_origin().x_26_6(), at.x_26_6() + shift.x_26_6());
        ensure_eq!(glyph.draw_origin().y_26_6(), at.y_26_6() + shift.y_26_6());
        for (raw, value) in [
            (at.x_26_6(), at.x()),
            (at.y_26_6(), at.y()),
            (step.x_26_6(), step.x()),
            (step.y_26_6(), step.y()),
            (shift.x_26_6(), shift.x()),
            (shift.y_26_6(), shift.y()),
            (glyph.font_size_26_6().units(), glyph.font_size()),
        ] {
            check_fixed(raw, value)?;
        }
        ensure!(glyph.variations().is_empty());
        ensure!(glyph.cell_bounds().height() > 0.0);
        if let Some(annotation) = glyph.annotation() {
            ensure_eq!(glyph.construct(), Some(annotation.construct()));
            ensure!("かん".get(annotation.range()).is_some());
        }
    }
    ensure!(!layout.diagnostics().is_empty());
    for diagnostic in layout.diagnostics() {
        ensure_eq!(diagnostic.severity(), Severity::Warning);
        ensure!(
            diagnostic
                .range()
                .is_none_or(|range| layout.source().get(range).is_some())
        );
        ensure!(!diagnostic.message().is_empty());
        ensure!(diagnostic.jlreq().is_none_or(|section| !section.is_empty()));
    }

    Ok(())
}

#[test]
fn editing_accessors_refuse_invalid_coordinates() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let mut builder = DocumentBuilder::new("漢 \u{10ffff}");
    builder.group_ruby(0..3, "かん")?;
    let document = builder.build()?;
    let layout = jlreq::layout_document(&document, &fonts, layout_options(160.0, 16.0)?)?;
    for test_point in [
        Point::try_new(-10_000.0, -10_000.0)?,
        Point::try_new(10_000.0, 10_000.0)?,
        Point::default(),
    ] {
        let hit = layout.hit_test(test_point);
        ensure!(hit.byte_offset() <= layout.source().len());
        ensure!(matches!(
            hit.affinity(),
            Affinity::Upstream | Affinity::Downstream
        ));
        if test_point != Point::default() {
            ensure!(!hit.is_inside());
        }
    }
    ensure_eq!(
        layout.hit_test_xy(0.0, 0.0)?,
        layout.hit_test(Point::default())
    );
    expected_layout_error(layout.hit_test_xy(f32::NAN, 0.0))?;
    ensure!(
        layout
            .caret_rect(layout.source().len() + 1, Affinity::Downstream,)
            .is_none()
    );
    ensure!(layout.caret_rect(1, Affinity::Downstream).is_none());
    ensure_eq!(layout.selection_rects(0..0), []);
    ensure_eq!(layout.selection_rects(0..layout.source().len() + 1), []);
    for rect in layout.selection_rects(0..layout.source().len()) {
        for (raw, value) in [
            (rect.x_26_6(), rect.x()),
            (rect.y_26_6(), rect.y()),
            (rect.width_26_6(), rect.width()),
            (rect.height_26_6(), rect.height()),
        ] {
            check_fixed(raw, value)?;
        }
    }

    Ok(())
}

#[test]
fn empty_layouts_and_lines_have_total_editing_queries() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let blank_line = jlreq::layout("\n", &fonts, layout_options(100.0, 16.0)?)?;
    ensure!(blank_line.caret_rect(0, Affinity::Downstream).is_some());
    let empty = jlreq::layout("", &fonts, layout_options(100.0, 16.0)?)?;
    let empty_hit = empty.hit_test(Point::default());
    ensure_eq!(empty_hit.byte_offset(), 0);
    ensure_eq!(empty_hit.affinity(), Affinity::Downstream);
    ensure!(!empty_hit.is_inside());
    Ok(())
}
/// A span set narrower than the size it is declared at, and one set flatter.
///
/// JLReq describes neither: the vendored specification names no such processing, and `GlyphScale` says so in its own documentation.
/// What this is, is the two-number channel [ADR 0033](../../../docs/adr/0033-one-character-size-is-two-numbers.md) built for ruby,
/// offered on an ordinary span —
/// [ADR 0027](../../../docs/adr/0027-typed-authored-content.md) excluded it until that contract change was designed, and it now is.
#[test]
fn a_span_can_be_narrowed_or_flattened() -> Result<(), Box<dyn Error>> {
    let (fonts, _, _) = fixture_fonts()?;
    let options = layout_options(4096.0, 16.0)?;

    let plain = jlreq::layout("日本語組版", &fonts, options.clone())?;
    let widths: Vec<i32> = plain
        .glyphs()
        .map(|glyph| glyph.cell_bounds().width_26_6())
        .collect();

    let mut narrow = DocumentBuilder::new("日本語組版");
    narrow.span(
        0..15,
        SpanStyle::plain().with_scale(jlreq::GlyphScale::try_new(0.5, 1.0)?),
    )?;
    let narrow = jlreq::layout_document(&narrow.build()?, &fonts, options.clone())?;
    for (glyph, plain_width) in narrow.glyphs().zip(widths.iter()) {
        let cell = glyph.cell_bounds();
        ensure_eq!(
            cell.width_26_6(),
            plain_width / 2,
            "the cell narrows with the em"
        );
        ensure_eq!(
            cell.height_26_6(),
            16 * 64,
            "and keeps the height it was declared at"
        );
        ensure_eq!(glyph.font_size_26_6().units(), 16 * 64);
        ensure_eq!(glyph.inline_size_26_6().units(), 16 * 64 / 2);
    }

    let mut flat = DocumentBuilder::new("日本語組版");
    flat.span(
        0..15,
        SpanStyle::plain().with_scale(jlreq::GlyphScale::try_new(1.0, 0.5)?),
    )?;
    let flat = jlreq::layout_document(&flat.build()?, &fonts, options)?;
    for (glyph, plain_width) in flat.glyphs().zip(widths.iter()) {
        let cell = glyph.cell_bounds();
        ensure_eq!(cell.width_26_6(), *plain_width, "the cell keeps its width");
        ensure_eq!(cell.height_26_6(), 16 * 64 / 2, "and is half as tall");
        ensure_eq!(glyph.font_size_26_6().units(), 16 * 64 / 2);
        ensure_eq!(glyph.inline_size_26_6().units(), 16 * 64);
    }

    ensure!(jlreq::verify::inspect(&flat).is_sound());
    ensure!(jlreq::verify::inspect(&narrow).is_sound());
    Ok(())
}

/// The two-number channel reads back what was stated, and refuses what it says it refuses.
///
/// The test above builds a `GlyphScale` and looks at the glyphs; nothing read the scale itself back, so every accessor on it — and every clause of the validation that admits one — was a promise no input tested.
#[test]
fn a_glyph_scale_reports_its_own_axes_and_refuses_what_is_not_a_fraction()
-> Result<(), Box<dyn Error>> {
    use jlreq::GlyphScale;

    ensure!(GlyphScale::NONE.is_none());
    ensure!(GlyphScale::NONE.is_none());
    ensure!((GlyphScale::NONE.inline() - 1.0).abs() < f32::EPSILON);
    ensure!((GlyphScale::NONE.block() - 1.0).abs() < f32::EPSILON);

    let narrowed = GlyphScale::try_new(0.5, 1.0)?;
    ensure!(
        (narrowed.inline() - 0.5).abs() < f32::EPSILON,
        "{}",
        narrowed.inline()
    );
    ensure!(
        (narrowed.block() - 1.0).abs() < f32::EPSILON,
        "{}",
        narrowed.block()
    );

    let flattened = GlyphScale::try_new(1.0, 0.25)?;
    ensure!(
        (flattened.block() - 0.25).abs() < f32::EPSILON,
        "{}",
        flattened.block()
    );
    ensure!(
        (flattened.inline() - 1.0).abs() < f32::EPSILON,
        "{}",
        flattened.inline()
    );

    ensure!(
        !narrowed.is_none(),
        "narrowed on the inline axis is not none"
    );
    ensure!(
        !flattened.is_none(),
        "flattened on the block axis is not none"
    );

    for (inline, block, why) in [
        (f32::NAN, 1.0_f32, "not a number"),
        (f32::INFINITY, 1.0, "not finite"),
        (0.0, 1.0, "not above zero"),
        (-0.5, 1.0, "negative"),
        (1.5, 1.0, "larger than the declared size"),
        (1.0, f32::NAN, "not a number on the block axis"),
        (1.0, 2.0, "larger than the declared size on the block axis"),
    ] {
        let refused = expected_layout_error(GlyphScale::try_new(inline, block))?;
        ensure_eq!(refused.code(), "layout.invalid-option", "{why}");
        ensure!(
            refused
                .message()
                .is_some_and(|said| said.contains("fraction of the declared size")),
            "{why}: {refused}"
        );
    }
    Ok(())
}
