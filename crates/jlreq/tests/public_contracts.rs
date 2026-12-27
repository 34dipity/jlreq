// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Check the facade's published units, rejections and default limits.

use std::num::NonZeroU16;

mod options_support;

use options_support::layout_options;

use jlreq::{
    DocumentBuilder, FontLibrary, FontSize, FontVariation, GridCounts, LayoutError, LayoutOptions,
    LineExtent, OpenTypeTag, OptionKind, PageFormat, ParagraphStyle, ResourceLimits, RubyScale,
    SpanStyle, Style, TabAlignment,
    core::{CompositionLimits, Size},
};

/// Three different counts, so that an exchange of two changes the page.
const COUNTS: GridCounts = GridCounts {
    characters_per_line: 15,
    lines_per_column: 8,
    columns: 2,
};

#[test]
fn a_region_limit_and_a_label_gap_have_separate_codes() {
    let plan = jlreq::RegionPlan::builder(20.0).unwrap();
    for error in [
        jlreq::RegionPlan::builder(f32::NAN).unwrap_err(),
        plan.extents([10.0, 0.0]).unwrap_err(),
    ] {
        assert_eq!(error.code(), "option.region-extent");
        assert_eq!(refused_option(&error), Some(OptionKind::RegionExtent));
    }
    let labels = jlreq::PageLabels::new(FontSize::try_new(8.0).unwrap());
    let gap = labels.with_gap(-1.0).unwrap_err();
    assert_eq!(gap.code(), "option.label-gap");
    assert_eq!(refused_option(&gap), Some(OptionKind::LabelGap));
}

#[test]
fn continuous_and_paged_layouts_use_one_replay_header() {
    let document = DocumentBuilder::new("ab").build().unwrap();
    let fonts = FontLibrary::new();
    let page = PageFormat::try_new(FontSize::try_new(8.0).unwrap(), COUNTS).unwrap();
    for options in [
        LayoutOptions::for_pages(page),
        layout_options(100.0, 8.0).unwrap(),
    ] {
        let text = jlreq::replay::write(&document, &options, &fonts);
        assert_eq!(text.lines().next(), Some("jlreq.replay/1"));
        let saved = jlreq::replay::read(&text).unwrap();
        assert_eq!(saved.document(), &document);
        assert_eq!(saved.options(), &options);
        let unknown = text.replacen(jlreq::replay::FORMAT, "jlreq.replay/2", 1);
        assert!(matches!(
            jlreq::replay::read(&unknown),
            Err(error) if error.code() == "replay.unknown-format"
        ));
    }
}

#[test]
fn label_and_furiwake_gaps_keep_their_codes_in_replay() {
    let labels = jlreq::PageLabels::new(FontSize::try_new(8.0).unwrap());
    let mut document = DocumentBuilder::new("ab");
    let prefix = "jlreq.replay/1\ntext \"ab\"\noption font-size=512 line-extent=1024\n";
    for (code, error, field) in [
        (
            "option.label-gap",
            labels.with_gap(-1.0).unwrap_err(),
            "labels font-size=512 gap=-64",
        ),
        (
            "option.furiwake-line-gap",
            document.furiwake(0..2, 2, -1.0).unwrap_err(),
            "construct furiwake range=0..2 columns=2 line-gap=-64",
        ),
    ] {
        let replay = jlreq::replay::read(&format!("{prefix}{field}\n")).unwrap_err();
        assert_eq!(replay.code(), code);
        assert_eq!(error.code(), code);
        assert_eq!(refused_option(&replay), refused_option(&error));
    }
}

#[test]
fn the_reader_and_the_builder_identify_each_parallel_distance() {
    let size = FontSize::try_new(5.0).unwrap();
    let area = jlreq::ParallelNoteArea::try_new(jlreq::ParallelNoteEdge::Right, size, 3).unwrap();
    let prefix = "jlreq.replay/1\ntext \"ab\"\noption font-size=512 characters-per-line=2 lines-per-column=3 columns=1 column-gap=0 parallel-edge=right parallel-cell=320 parallel-characters=3 ";
    for (code, error, field) in [
        (
            "option.line-gap",
            area.with_line_gap(-1.0).unwrap_err(),
            "parallel-line-gap=-64",
        ),
        (
            "option.parallel-note-gap",
            area.with_note_gap(-1.0).unwrap_err(),
            "parallel-note-gap=-64",
        ),
        (
            "option.parallel-clearance",
            area.with_clearance(-1.0).unwrap_err(),
            "parallel-clearance=-64",
        ),
    ] {
        assert_eq!(error.code(), code);
        let replay = jlreq::replay::read(&format!("{prefix}{field}\n")).unwrap_err();
        assert_eq!(replay.code(), code);
        assert_eq!(refused_option(&replay), refused_option(&error));
    }
}

#[test]
fn a_rejected_table_field_keeps_its_code_in_replay() {
    let table = jlreq::Table::try_new(8.0, &[1.0]).unwrap();
    let prefix = "jlreq.replay/1\ntext \"ab\"\noption font-size=512 line-extent=1024\ntable id=t target=p offset=0 ";
    for (kind, code, error, field) in [
        (
            OptionKind::TableInline,
            "option.table-inline",
            jlreq::Table::try_new(0.0, &[1.0]).unwrap_err(),
            "inline=0 rows=64",
        ),
        (
            OptionKind::TableRows,
            "option.table-rows",
            jlreq::Table::try_new(8.0, &[0.0]).unwrap_err(),
            "inline=512 rows=0",
        ),
        (
            OptionKind::TableCaption,
            "option.table-caption",
            table.clone().with_caption(&[0.0]).unwrap_err(),
            "inline=512 rows=64 caption=0",
        ),
        (
            OptionKind::TableHeader,
            "option.table-header",
            table.clone().with_header(&[0.0]).unwrap_err(),
            "inline=512 rows=64 header=0",
        ),
        (
            OptionKind::TableGap,
            "option.table-gap",
            table.with_gap(-1.0).unwrap_err(),
            "inline=512 rows=64 gap=-64",
        ),
    ] {
        assert_eq!(error.code(), code);
        assert_eq!(refused_option(&error), Some(kind));
        let replay = jlreq::replay::read(&format!("{prefix}{field}\n")).unwrap_err();
        assert_eq!(replay.code(), code);
        assert_eq!(refused_option(&replay), refused_option(&error));
    }
}

#[test]
fn a_rejected_picture_dimension_keeps_its_code_in_replay() {
    let picture = jlreq::Illustration::try_new(8.0, 1.0).unwrap();
    let prefix = "jlreq.replay/1\ntext \"ab\"\noption font-size=512 line-extent=1024\nillustration id=image target=p offset=0 ";
    for (kind, code, error, field) in [
        (
            OptionKind::IllustrationInline,
            "option.illustration-inline",
            jlreq::Illustration::try_new(0.0, 1.0).unwrap_err(),
            "inline=0 block=64",
        ),
        (
            OptionKind::IllustrationBlock,
            "option.illustration-block",
            jlreq::Illustration::try_new(8.0, 0.0).unwrap_err(),
            "inline=512 block=0",
        ),
        (
            OptionKind::IllustrationGap,
            "option.illustration-gap",
            picture
                .wrap_with(jlreq::IllustrationSide::InlineStart, -1.0, 1)
                .unwrap_err(),
            "inline=512 block=64 gap=-64 minimum-cells=1",
        ),
    ] {
        assert_eq!(error.code(), code);
        assert_eq!(refused_option(&error), Some(kind));
        let replay = jlreq::replay::read(&format!("{prefix}{field}\n")).unwrap_err();
        assert_eq!(replay.code(), code);
        assert_eq!(refused_option(&replay), refused_option(&error));
    }
}

#[test]
fn parallel_note_gaps_keep_the_other_distance() {
    let size = FontSize::try_new(8.0).unwrap();
    let base = jlreq::ParallelNoteArea::try_new(jlreq::ParallelNoteEdge::Head, size, 15).unwrap();
    assert_eq!(base.clearance(), None);
    let line = base.with_line_gap(1.25).unwrap();
    assert_eq!(line.line_gap().to_bits(), 1.25_f32.to_bits());
    assert_eq!(line.note_gap().to_bits(), base.note_gap().to_bits());
    let note = base.with_note_gap(2.75).unwrap();
    assert_eq!(note.note_gap().to_bits(), 2.75_f32.to_bits());
    assert_eq!(note.line_gap().to_bits(), base.line_gap().to_bits());
    let gaps = note.with_line_gap(1.25).unwrap();
    assert_eq!(gaps, line.with_note_gap(2.75).unwrap());
    let area = gaps.with_clearance(3.5).unwrap();
    assert_eq!(area.clearance().map(f32::to_bits), Some(3.5_f32.to_bits()));
    let line_error = area.with_line_gap(-1.0).unwrap_err();
    assert_eq!(refused_option(&line_error), Some(OptionKind::LineGap));
    let note_error = area.with_note_gap(f32::NAN).unwrap_err();
    assert_eq!(
        refused_option(&note_error),
        Some(OptionKind::ParallelNoteGap)
    );
    let clearance = area.with_clearance(-1.0).unwrap_err();
    assert_eq!(
        refused_option(&clearance),
        Some(OptionKind::ParallelClearance)
    );
}

#[test]
fn a_reading_cannot_start_inside_the_previous_grapheme() {
    for mono in [true, false] {
        let mut builder = DocumentBuilder::new("ab");
        let before = builder.build().unwrap();
        let readings = ["a", "\u{301}"];
        let result = if mono {
            builder.mono_ruby(0..2, readings)
        } else {
            builder.jukugo_ruby(0..2, readings)
        };
        let error = result.unwrap_err();
        assert_eq!(error.code(), "document.invalid-ruby-run");
        assert_eq!(error.range(), Some(1..2));
        assert_eq!(builder.build().unwrap(), before);
        builder.mono_ruby(0..2, ["a\u{301}", "b"]).unwrap();
        builder.build().unwrap();
    }
}

#[test]
fn both_ruby_helpers_document_the_error_for_the_wrong_number_of_readings() {
    let source = include_str!("../src/document.rs");
    let mut builder = DocumentBuilder::new("漢字");
    let missing = builder.mono_ruby(0..6, ["かん"]).unwrap_err();
    let extra = builder.jukugo_ruby(0..3, ["かん", "じ"]).unwrap_err();
    for (method, error) in [("mono_ruby", missing), ("jukugo_ruby", extra)] {
        let marker = format!("pub fn {method}");
        let (before, _) = source.split_once(&marker).expect("a public ruby helper");
        let mut errors = before
            .trim_end()
            .lines()
            .rev()
            .map(str::trim_start)
            .take_while(|line| line.starts_with("///") && *line != "/// # Errors");
        assert!(errors.any(|line| line.contains(error.code())));
    }
}

#[test]
fn page_gaps_can_be_set_and_restored_independently() {
    let size = FontSize::try_new(12.0).unwrap();
    let base = PageFormat::try_new(size, COUNTS).unwrap();
    let line = base.with_line_gap(1.25).unwrap();
    assert_eq!(line.line_gap().to_bits(), 1.25_f32.to_bits());
    assert_eq!(line.column_gap().to_bits(), base.column_gap().to_bits());
    assert_eq!(line.with_line_gap(base.line_gap()).unwrap(), base);
    let column = base.with_column_gap(2.5).unwrap();
    assert_eq!(column.column_gap().to_bits(), 2.5_f32.to_bits());
    assert_eq!(column.line_gap().to_bits(), base.line_gap().to_bits());
    assert_eq!(column.with_column_gap(base.column_gap()).unwrap(), base);
    let gaps = line.with_column_gap(2.5).unwrap();
    assert_eq!(gaps, column.with_line_gap(1.25).unwrap());
}

#[test]
fn page_dimensions_keep_both_column_minima_and_distinct_gaps() {
    let size = FontSize::try_new(12.0).unwrap();
    let base = PageFormat::try_new(size, COUNTS).unwrap();
    assert_eq!(base.font_size(), size);
    let minima = |page: PageFormat| [page.orphan(), page.widow()];
    assert_eq!(minima(base), [NonZeroU16::MIN; 2]);
    let orphan = NonZeroU16::new(2).unwrap();
    let widow = NonZeroU16::new(3).unwrap();
    let line = base.with_line_gap(1.25).unwrap();
    let gaps = line.with_column_gap(2.5).unwrap();
    let before = gaps.with_orphan(orphan);
    assert_eq!(minima(before), [orphan, NonZeroU16::MIN]);
    let after = gaps.with_widow(widow);
    assert_eq!(minima(after), [NonZeroU16::MIN, widow]);
    let format = before.with_widow(widow);
    assert_eq!(format, after.with_orphan(orphan));
    assert_eq!(format.with_orphan(NonZeroU16::MAX).widow(), widow);
    assert_eq!(format.with_widow(NonZeroU16::MAX).orphan(), orphan);
    let counts = GridCounts {
        characters_per_line: format.characters_per_line(),
        lines_per_column: format.lines_per_column(),
        columns: format.columns(),
    };
    assert_eq!(counts, COUNTS);
    assert_eq!(format.line_gap().to_bits(), 1.25_f32.to_bits());
    assert_eq!(format.column_gap().to_bits(), 2.5_f32.to_bits());
    let options = LayoutOptions::for_pages(format);
    assert_eq!(options.font_size(), size);
    let measure = LineExtent::try_new(180.0).unwrap();
    assert_eq!(options.line_extent(), measure);
}

#[test]
fn ruby_scale_and_budgets_start_at_the_published_defaults() {
    assert_eq!(jlreq::replay::DEFAULT_ATTEMPTS, 10_000);
    assert_eq!(jlreq::trace::DocumentTrace::new().max_events(), 1_000_000);
    assert_eq!(
        Style::default().ruby_alignment(),
        jlreq::style::RubyAlignment::Nakatsuki
    );
    let options = layout_options(64.0, 12.0).unwrap();
    assert_eq!(options.ruby_scale(), RubyScale::HALF);
    let glyphs = jlreq::GlyphScale::try_new(0.75, 0.25).unwrap();
    assert_eq!(SpanStyle::plain().with_scale(glyphs).scale(), glyphs);
    let scale = RubyScale::try_new(0.25, 0.75).unwrap();
    let changed = options.with_ruby_scale(scale);
    assert_eq!(changed.ruby_scale(), scale);
    assert_eq!(changed.ruby_scale().inline().to_bits(), 0.25_f32.to_bits());
    assert_eq!(changed.ruby_scale().block().to_bits(), 0.75_f32.to_bits());
    assert_eq!(ResourceLimits::default(), ResourceLimits::DEFAULT);
    assert_eq!(jlreq::trace::DocumentTrace::DEFAULT_MAX_EVENTS, 1_000_000);
}

#[test]
fn tab_stops_return_the_quantized_position_and_requested_alignment() {
    const SUBPIXEL: f32 = 1.0 / 64.0;
    const MIDPOINT: f32 = 1.0 + SUBPIXEL / 2.0;
    const ALIGNMENTS: [TabAlignment; 4] = {
        match TabAlignment::Start {
            TabAlignment::Start
            | TabAlignment::Center
            | TabAlignment::End
            | TabAlignment::Character(_) => {},
        }
        [
            TabAlignment::Start,
            TabAlignment::Center,
            TabAlignment::End,
            TabAlignment::Character('。'),
        ]
    };
    for alignment in ALIGNMENTS {
        for (position, expected) in [
            (SUBPIXEL, SUBPIXEL),
            (MIDPOINT - SUBPIXEL / 4.0, 1.0),
            (MIDPOINT, 1.0 + SUBPIXEL),
            (MIDPOINT + SUBPIXEL / 4.0, 1.0 + SUBPIXEL),
        ] {
            let stop = jlreq::TabStop::try_new(position, alignment).unwrap();
            assert_eq!(jlreq::TabStop::position(stop).to_bits(), expected.to_bits());
            assert_eq!(jlreq::TabStop::alignment(stop), alignment);
        }
    }
}

/// The option that an error names, if the error refuses an option.
const fn refused_option(error: &LayoutError) -> Option<OptionKind> {
    if let LayoutError::InvalidOption { option, .. } = error {
        Some(*option)
    } else {
        None
    }
}

#[test]
fn a_required_length_names_the_option_that_it_refuses() {
    const BEYOND_THE_RANGE: f32 = 8_388_608.0;
    for value in [0.0, -1.0, BEYOND_THE_RANGE, f32::INFINITY, f32::NAN] {
        let extent = LineExtent::try_new(value).unwrap_err();
        assert_eq!(refused_option(&extent), Some(OptionKind::LineExtent));
        let size = FontSize::try_new(value).unwrap_err();
        assert_eq!(refused_option(&size), Some(OptionKind::FontSize));
    }
    for (value, units) in [(1.0 / 64.0, 1), (BEYOND_THE_RANGE - 1.0, 536_870_848)] {
        let extent = LineExtent::try_new(value).unwrap();
        let size = FontSize::try_new(value).unwrap();
        assert_eq!((extent.value_26_6(), size.value_26_6()), (units, units));
    }
}

#[test]
fn a_required_length_rounds_to_the_nearest_subpixel() {
    const HALF_A_SUBPIXEL: f32 = 1.0 / 128.0;
    let extent = |value: f32| LineExtent::try_new(value).unwrap();
    assert_eq!(extent(16.0 + HALF_A_SUBPIXEL / 2.0), extent(16.0));
    assert!(extent(16.0) < extent(16.0 + HALF_A_SUBPIXEL));
    let size = |value: f32| FontSize::try_new(value).unwrap();
    assert_eq!(size(16.0 + HALF_A_SUBPIXEL / 2.0), size(16.0));
    assert!(size(16.0) < size(16.0 + HALF_A_SUBPIXEL));
}

#[test]
fn a_style_returns_the_length_that_it_was_given() {
    let size = FontSize::try_new(20.0).unwrap();
    let span = SpanStyle::plain();
    assert_eq!(span.font_size(), None);
    assert_eq!(span.with_font_size(size).font_size(), Some(size));
    let extent = LineExtent::try_new(120.0).unwrap();
    let paragraph = ParagraphStyle::new();
    assert_eq!(paragraph.line_extent(), None);
    let narrow = paragraph.with_line_extent(extent);
    assert_eq!(narrow.line_extent(), Some(extent));
}

#[test]
fn layout_options_start_from_a_line_extent_and_a_font_size() {
    let extent = LineExtent::try_new(100.125).unwrap();
    let size = FontSize::try_new(16.25).unwrap();
    assert_eq!((extent.value_26_6(), size.value_26_6()), (6_408, 1_040));
    assert_eq!(extent.value().to_bits(), 100.125_f32.to_bits());
    assert_eq!(size.value().to_bits(), 16.25_f32.to_bits());
    let options = LayoutOptions::new(extent, size);
    assert_eq!((options.line_extent(), options.font_size()), (extent, size));
}

#[test]
fn option_errors_identify_the_rejected_dimension() {
    let options = layout_options(64.0, 12.0).unwrap();
    let size = FontSize::try_new(12.0).unwrap();
    let page = PageFormat::try_new(size, COUNTS).unwrap();
    let overlong = GridCounts {
        characters_per_line: 8_388_608,
        ..COUNTS
    };
    let tag = OpenTypeTag::try_new("wght").unwrap();
    let mut document = DocumentBuilder::new("ab");
    for (error, expected, code) in [
        (
            PageFormat::try_new(FontSize::try_new(1.0).unwrap(), overlong).unwrap_err(),
            OptionKind::PageFormat,
            "option.page-format",
        ),
        (
            RubyScale::try_new(0.0, 1.0).unwrap_err(),
            OptionKind::RubyScale,
            "option.ruby-scale",
        ),
        (
            jlreq::GlyphScale::try_new(0.0, 1.0).unwrap_err(),
            OptionKind::GlyphScale,
            "option.glyph-scale",
        ),
        (
            jlreq::TabStop::try_new(0.0, TabAlignment::Start).unwrap_err(),
            OptionKind::TabStop,
            "option.tab-stop",
        ),
        (
            page.with_column_gap(-1.0).unwrap_err(),
            OptionKind::ColumnGap,
            "option.column-gap",
        ),
        (
            options.clone().with_first_line_indent(-1.0).unwrap_err(),
            OptionKind::FirstLineIndent,
            "option.first-line-indent",
        ),
        (
            options.clone().with_language("").unwrap_err(),
            OptionKind::Language,
            "option.language",
        ),
        (
            options.with_tab_width(0).unwrap_err(),
            OptionKind::TabWidth,
            "option.tab-width",
        ),
        (
            OpenTypeTag::try_new("bad").unwrap_err(),
            OptionKind::Tag,
            "option.tag",
        ),
        (
            document.furiwake(0..2, 2, -1.0).unwrap_err(),
            OptionKind::FuriwakeLineGap,
            "option.furiwake-line-gap",
        ),
        (
            FontVariation::try_new(tag, f32::NAN).unwrap_err(),
            OptionKind::Variation,
            "option.variation",
        ),
    ] {
        assert_eq!(refused_option(&error), Some(expected), "{error}");
        assert_eq!(error.code(), code);
        assert!(error.message().is_some());
        assert_eq!(error.range(), None);
    }
}

#[test]
fn document_and_replay_failures_distinguish_ranges_from_format_errors() {
    let mut document = DocumentBuilder::new("日");
    let error = document.span(0..1, SpanStyle::plain()).unwrap_err();
    assert!(matches!(error, LayoutError::InvalidDocument { .. }));
    assert_eq!(error.code(), "document.invalid-span-range");
    assert_eq!(error.range(), Some(0..1));
    let replay_error = jlreq::replay::read("").unwrap_err();
    assert!(matches!(replay_error, LayoutError::InvalidReplay { .. }));
    assert_eq!(replay_error.code(), "replay.unknown-format");
    assert_eq!(replay_error.range(), None);
}

#[test]
fn a_foreign_font_identifier_differs_from_invalid_font_bytes() {
    let mut fonts = FontLibrary::new();
    let malformed = fonts.register_font(&b""[..]).unwrap_err();
    assert_eq!(malformed, LayoutError::InvalidFont { face_index: 0 });
    assert_eq!(malformed.code(), "font.invalid");
    let id = fonts
        .register_font(font_test_data::NOTO_SANS_JP_CFF)
        .unwrap();
    let mut foreign = FontLibrary::new();
    let error = foreign.set_primary(&id).unwrap_err();
    assert!(matches!(error, LayoutError::InvalidFontRequest { .. }));
    assert_eq!(error.code(), "font.unknown-id");
    assert_eq!(foreign.primary(), None);
}

#[test]
fn core_errors_keep_the_original_cause_and_stable_code() {
    let style = Style::builder().answer("absent", "x").unwrap_err();
    let input = Size::square(0).unwrap_err();
    let budget = CompositionLimits::DEFAULT
        .with_max_search_transitions(1)
        .charge_search_transitions(1, 1)
        .unwrap_err();
    let composition = LayoutError::from(budget);
    assert_eq!(composition.message(), Some(budget.message()));
    assert_eq!(
        std::error::Error::source(&composition)
            .and_then(|cause| cause.downcast_ref::<jlreq::core::ComposeError>()),
        Some(&budget)
    );
    let invalid_style = LayoutError::from(style);
    assert_eq!(invalid_style, LayoutError::InvalidStyle(style));
    assert_eq!(invalid_style.code(), "style.unknown-question");
    assert_eq!(
        invalid_style.message(),
        Some("no policy question has that published name")
    );
    for (error, variant, code) in [
        (
            LayoutError::from(input.clone()),
            LayoutError::CoreInput(input),
            "input.invalid-size",
        ),
        (
            composition,
            LayoutError::CoreComposition(budget),
            "compose.transition-limit",
        ),
    ] {
        assert_eq!(error, variant);
        assert_eq!(error.code(), code);
        assert!(std::error::Error::source(&error).is_some());
    }
}

#[test]
fn document_blocks_return_only_their_own_headings_and_note_anchors() {
    use jlreq::{Anchor, BlockHeading, Endnote, Illustration, InlineHeading, SpanningHeading};
    let mut builder = DocumentBuilder::new("a\nb\nc\nde\nf\ng\nh\ni");
    let title = BlockHeading::new(2).unwrap();
    let span = SpanningHeading::new(title, 2).unwrap();
    let inline = InlineHeading::run_in();
    let mark = Anchor::new("body", 1);
    let plate = Illustration::try_new(8.0, 4.0).unwrap();
    builder
        .heading("title", 0..1, title)
        .unwrap()
        .spanning_heading("span", 2..3, span)
        .unwrap()
        .inline_heading("inline", 4..5, inline)
        .unwrap()
        .paragraph("body", 6..8)
        .unwrap()
        .footnote("foot", 9..10, mark.clone())
        .unwrap()
        .sidenote("side", 11..12, mark.clone())
        .unwrap()
        .parallel_note("parallel", 13..14, mark.clone())
        .unwrap()
        .endnote("end", 15..16, Endnote::new(mark.clone()))
        .unwrap()
        .illustration("image", mark.clone(), plate)
        .unwrap();
    let document = builder.build().unwrap();
    assert_eq!(
        document.illustrations().collect::<Vec<_>>(),
        [("image", &mark, plate)]
    );
    assert_eq!(document.blocks().len(), 8);
    for block in document.blocks() {
        assert_eq!(
            block.heading(),
            matches!(block.id(), "title" | "span").then_some(title)
        );
        assert_eq!(
            block.spanning_heading(),
            (block.id() == "span").then_some(span)
        );
        assert_eq!(
            block.inline_heading(),
            (block.id() == "inline").then_some(inline)
        );
        assert_eq!(block.footnote(), (block.id() == "foot").then_some(&mark));
        assert_eq!(block.sidenote(), (block.id() == "side").then_some(&mark));
        assert_eq!(
            block.parallel_note(),
            (block.id() == "parallel").then_some(&mark)
        );
        assert_eq!(
            block.endnote().map(Endnote::anchor),
            (block.id() == "end").then_some(&mark)
        );
    }
    assert_eq!(mark.block_id(), "body");
    assert_eq!(mark.offset(), 1);
}

#[test]
fn page_label_diagnostics_and_column_indices_belong_to_the_rendered_page() {
    use jlreq::{PageLabels, ParallelNoteArea, ParallelNoteEdge, WritingMode};
    let note_size = FontSize::try_new(6.5).unwrap();
    let side = ParallelNoteArea::try_new(ParallelNoteEdge::Head, note_size, 5).unwrap();
    assert_eq!(side.writing_mode(), WritingMode::VerticalRl);
    assert_eq!(side.font_size(), note_size);
    let label_size = FontSize::try_new(8.0).unwrap();
    let labels = PageLabels::new(label_size);
    assert_eq!(labels.font_size(), label_size);
    let mut builder = DocumentBuilder::new("本");
    builder.page_labels(labels);
    let mut fonts = FontLibrary::new();
    fonts
        .register_font(font_test_data::NOTO_SANS_JP_CFF)
        .unwrap();
    let format = PageFormat::try_new(FontSize::try_new(16.0).unwrap(), COUNTS).unwrap();
    let options = LayoutOptions::for_pages(format);
    let layout = jlreq::layout_document(&builder.build().unwrap(), &fonts, options).unwrap();
    let page = layout.pages().first().unwrap();
    let label = page.page_number().unwrap();
    assert_eq!(label.text(), "1");
    let codes: Vec<_> = label
        .diagnostics()
        .iter()
        .map(jlreq::Diagnostic::code)
        .collect();
    assert_eq!(codes, ["font.missing-glyph"]);
    assert_eq!(page.columns().first().unwrap().index(), 0);
}

#[test]
fn region_limits_reach_the_flow_search() {
    let mut fonts = FontLibrary::new();
    fonts
        .register_font(font_test_data::NOTO_SANS_JP_CFF)
        .unwrap();
    let layout = jlreq::layout("日本", &fonts, layout_options(12.0, 12.0).unwrap()).unwrap();
    let plan = jlreq::RegionPlan::builder(12.0).unwrap();
    let limits = ResourceLimits::DEFAULT.with_max_core_operations(0);
    let bounded = plan.limits(limits).build().unwrap();
    assert_eq!(
        layout.flow(&bounded).unwrap_err().code(),
        "compose.transition-limit"
    );
}
