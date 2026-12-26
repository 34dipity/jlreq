// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Lay arbitrary text out through the whole facade, with a real font and with arbitrary bytes registered as one.
//!
//! The first eight bytes choose the options, including line extents and font sizes that must be refused, and the rest is the text.
//! Every layout short enough to check must pass `jlreq::verify::inspect`, and `jlreq::layout` must answer what a reused `LayoutEngine` answers.
//! Every editing query must be total over any offset and affinity.
//! Whatever the engine was asked before, it must then answer a fixed input as a fresh engine does.
//! Every document this target can build must survive a replay bundle.

#![no_main]

mod entry;

mod support;

#[path = "../../crates/jlreq/tests/annotation_support/mod.rs"]
mod annotation_support;

use std::hint::black_box;
use std::sync::Arc;

use jlreq::{
    Affinity, BaseDirection, DocumentBuilder, FontLibrary, FontSize, LayoutEngine, LayoutOptions,
    LineExtent, ParagraphStyle, ResourceLimits, SpanStyle, TabAlignment, TabStop, Widow,
    WritingMode,
};
use support::{assert_ok, byte_text};

const MAX_TEXT_BYTES: usize = 16 * 1024;
const RECOVERY_LINE_EXTENT: f32 = 64.0;
const RECOVERY_FONT_SIZE: f32 = 16.0;

/// The most lines this target will check the geometry of.
///
/// `jlreq::verify::inspect` asks `hit_test` and `caret_rect` once per glyph and per line edge, and each of those scans the layout, so a very tall layout is quadratic to check.
/// Every layout is still composed; only the check is capped,
/// and the cap is well above the shapes a wrapped paragraph actually produces.
const MAX_VERIFIED_LINES: usize = 64;

/// Every layout the facade returns must be geometrically self-consistent: the cells a renderer draws into are the cells hit testing measures against and the cells carets are cut from.
/// A fuzzer is the only thing here that tries inputs nobody thought to write a test for.
fn check_geometry(layout: &jlreq::TextLayout) {
    if layout.lines().len() > MAX_VERIFIED_LINES {
        return;
    }
    let report = jlreq::verify::inspect(layout);
    assert!(report.is_sound(), "{:?}\n{report}", layout.source());
}

fn check_editing(layout: &jlreq::TextLayout, offset: usize, affinity: Affinity) {
    let source = layout.source();
    if let Some(index) = layout.line_index_at(offset) {
        assert!(offset <= source.len() && layout.lines().get(index).is_some());
    }
    if let Some(next) = layout.next_grapheme_boundary(offset) {
        assert!(next > offset && source.is_char_boundary(next));
    }
    if let Some(prev) = layout.prev_grapheme_boundary(offset) {
        assert!(prev < offset && source.is_char_boundary(prev));
    }
    for range in [
        layout.word_range_at(offset),
        layout.sentence_range_at(offset),
    ]
    .into_iter()
    .flatten()
    {
        assert!(source.get(range).is_some());
    }
    for stop in [
        layout.next_visual_caret(offset, affinity),
        layout.prev_visual_caret(offset, affinity),
        layout.caret_previous_line(offset, affinity),
        layout.caret_next_line(offset, affinity),
    ]
    .into_iter()
    .flatten()
    {
        assert!(source.is_char_boundary(stop.byte_offset()));
    }
    for rect in layout.selection_rects_filled(0..offset.min(source.len())) {
        assert!(rect.width() >= 0.0 && rect.height() >= 0.0);
    }
}

fn check_setup<T>(result: Result<T, jlreq::LayoutError>) {
    if let Err(error) = result {
        assert_ne!(error.code(), "");
    }
}

fn check_result(result: Result<jlreq::TextLayout, jlreq::LayoutError>) {
    match result {
        Ok(layout) => check_geometry(&layout),
        Err(error) => assert_ne!(error.code(), ""),
    }
}

fn sample_options(controls: &[u8], text_length: usize) -> Option<LayoutOptions> {
    let byte = |index: usize| controls.get(index).copied().unwrap_or_default();
    let line_extent = match byte(0) % 5 {
        0 => f32::NAN,
        1 => f32::INFINITY,
        2 => 0.0,
        3 => 1.0,
        _ => f32::from(byte(1)).mul_add(8.0, 16.0),
    };
    let font_size = match byte(2) % 4 {
        0 => f32::NEG_INFINITY,
        1 => 0.0,
        2 => 1.0,
        _ => f32::from(byte(3)).mul_add(0.25, 4.0),
    };
    let (Ok(line_extent), Ok(font_size)) = (
        LineExtent::try_new(line_extent),
        FontSize::try_new(font_size),
    ) else {
        return None;
    };
    let options = LayoutOptions::new(line_extent, font_size)
        .with_writing_mode(if byte(4) & 1 == 0 {
            WritingMode::HorizontalTb
        } else {
            WritingMode::VerticalRl
        })
        .with_base_direction(match byte(5) % 3 {
            0 => BaseDirection::Auto,
            1 => BaseDirection::LeftToRight,
            _ => BaseDirection::RightToLeft,
        })
        .with_limits(
            ResourceLimits::default()
                .with_max_input_bytes(text_length.max(MAX_TEXT_BYTES))
                .with_max_fonts(4)
                .with_max_font_bytes(2 * 1024 * 1024)
                .with_max_paragraphs(512)
                .with_max_runs(16 * 1024)
                .with_max_glyphs(64 * 1024)
                .with_max_constructs(512)
                .with_max_core_operations(250_000),
        );

    let options = assert_ok(
        options
            .with_widow(if byte(6) & 1 == 0 {
                Widow::Allow
            } else {
                Widow::MinimumClusters(u16::from(byte(6)))
            })
            .with_first_line_indent(f32::from(byte(7) % 32)),
        "an indent between 0 and 31 is representable",
    )?;
    let stop = assert_ok(
        TabStop::try_new(
            f32::from(byte(5)).mul_add(4.0, 1.0),
            TabAlignment::Character('.'),
        ),
        "a tab position between 1 and 1021 is positive and representable",
    )?;
    Some(options.with_tab_stops([stop]))
}

fn sample_document(text: &str, controls: &[u8]) -> Result<jlreq::Document, jlreq::LayoutError> {
    let byte = |index: usize| controls.get(index).copied().unwrap_or_default();
    let mut builder = DocumentBuilder::new(text);
    let half = text.len() / 2;
    check_setup(builder.span(0..half.max(1), SpanStyle::plain().with_family("Fuzz")));
    check_setup(builder.paragraph_style(
        0..text.len().max(1),
        ParagraphStyle::new().with_alignment(jlreq::Alignment::Center),
    ));
    check_setup(builder.furiwake(0..half.max(1), 2 + u16::from(byte(0) % 3), 0.5));
    check_setup(builder.discretionary_break(usize::from(byte(4))));
    builder.build()
}

fn check_replay(
    engine: &mut LayoutEngine,
    document: &jlreq::Document,
    valid_fonts: &FontLibrary,
    options: &LayoutOptions,
) {
    check_result(black_box(engine.layout_document(
        document,
        valid_fonts,
        options.clone(),
    )));

    let written = jlreq::replay::write(document, options, valid_fonts);
    let Some(bundle) = assert_ok(
        jlreq::replay::read(&written),
        "a bundle this crate wrote is one it reads",
    ) else {
        return;
    };
    assert_eq!(bundle.document(), document, "{written}");
    assert_eq!(bundle.options(), options, "{written}");
    assert!(bundle.mismatched_faces(valid_fonts).is_empty(), "{written}");
}

/// The fixed options under which a used engine and a fresh one must agree.
fn recovery_options() -> Option<LayoutOptions> {
    let size = FontSize::try_new(RECOVERY_FONT_SIZE);
    let options = LineExtent::try_new(RECOVERY_LINE_EXTENT)
        .and_then(|extent| Ok(LayoutOptions::new(extent, size?)));
    assert_ok(
        options,
        "the recovery check uses a valid fixed measure and font size",
    )
}

fn exercise(data: &[u8]) {
    let annotations = annotation_support::exercise(data);
    assert!(
        annotations
            .as_ref()
            .is_ok_and(|report| report == &annotation_support::EXPECTED),
        "mandatory SDK annotation exercise failed: {annotations:?}"
    );
    let controls = data.get(..8).unwrap_or(data);
    let body = data.get(controls.len()..).unwrap_or_default();
    let text_bytes = body
        .get(..body.len().min(MAX_TEXT_BYTES))
        .unwrap_or_default();
    let text = byte_text(text_bytes);
    let byte = |index: usize| controls.get(index).copied().unwrap_or_default();
    let Some(options) = sample_options(controls, text.len()) else {
        return;
    };
    let mut valid_fonts = FontLibrary::new();
    if valid_fonts
        .register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))
        .is_ok()
    {
        let mut engine = LayoutEngine::new();
        let result = black_box(engine.layout(&text, &valid_fonts, options.clone()));
        assert_eq!(
            result,
            black_box(jlreq::layout(&text, &valid_fonts, options.clone())),
            "one-shot and reused layouts differ"
        );
        match result {
            Ok(layout) => {
                check_geometry(&layout);
                let Some(offset) = usize::from(byte(1)).checked_mul(usize::from(byte(3))) else {
                    return;
                };
                let affinity = if byte(2) & 1 == 0 {
                    Affinity::Upstream
                } else {
                    Affinity::Downstream
                };
                check_editing(&layout, offset, affinity);
            },
            Err(error) => assert_ne!(error.code(), ""),
        }
        let Some(reference) = recovery_options() else {
            return;
        };
        assert_eq!(
            black_box(engine.layout("再利用", &valid_fonts, reference.clone())),
            LayoutEngine::new().layout("再利用", &valid_fonts, reference),
            "the engine answered differently after what it was asked before"
        );

        match sample_document(&text, controls) {
            Err(error) => assert_ne!(error.code(), ""),
            Ok(document) => {
                check_replay(&mut engine, &document, &valid_fonts, &options);
            },
        }
    }

    let mut arbitrary_fonts = FontLibrary::new();
    if arbitrary_fonts
        .register_font(Arc::<[u8]>::from(data))
        .is_ok()
    {
        let Some(foreign) = assert_ok(
            valid_fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF)),
            "the reference font registers",
        ) else {
            return;
        };
        assert!(black_box(arbitrary_fonts.get(&foreign)).is_none());
        check_result(black_box(jlreq::layout(&text, &arbitrary_fonts, options)));
    }
}
