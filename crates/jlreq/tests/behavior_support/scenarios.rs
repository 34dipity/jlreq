// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The trace scenarios the goldens record, the workload shapes, and every example's inputs, each as lock items.
//!
//! Every example means every one but `crates/jlreq/examples/system_fonts.rs`.
//! Its input is a family name looked up among the fonts the host has installed, so what it lays out differs from one machine to the next, and a lock item is a function of the corpus and the code alone.
//!
//! The goldens hold what each scenario *reasoned* and how many lines it came to; the lock holds everything it answered.
//! The scenarios are transcribed rather than shared, because each lives as a private function of its own test target, and a test target cannot reach into another.
//! A transcription that drifts from its original is still a fixed input with a fixed answer, which is all a lock needs; the names say where each came from.
//! The Arabic of the bidi inputs is escaped rather than written, as `tests/workload.rs` escapes its own, because a commit guard on some machines refuses newly added text in a script the machine does not write; the strings are the ones the originals hold.

use std::sync::Arc;

use jlreq::trace::{Categories, DocumentTrace};
use jlreq::{
    Alignment, BaseDirection, Document, DocumentBuilder, FontLibrary, FontStyle, FontVariation,
    LayoutEngine, LayoutOptions, OpenTypeTag, ParagraphStyle, ResourceLimits, RubyKind,
    ScriptPosition, SpanStyle, Style, TabAlignment, TabStop, Widow, WritingMode, replay,
};
use jlreq_core::trace::{Categories as CoreCategories, Trace};
use jlreq_core::{
    Break, Cluster, Composer, CompositionLimits, Construct, Frame, InputError, Paragraph, Ruby,
    RubyRun, ShapedText, Size, TabAlignment as CoreTabAlignment, TabStop as CoreTabStop,
    Widow as CoreWidow, WritingMode as CoreWritingMode,
};

use crate::facade;
use crate::lock::{self, Record};
use crate::{BehaviorError, Corpus};

/// The four faces the facade's acceptance suite registers, in its order.
pub(crate) fn fixture_fonts() -> Result<FontLibrary, BehaviorError> {
    let mut fonts = FontLibrary::new();
    for (bytes, family) in [
        (font_test_data::NOTO_SANS_JP_CFF, "Noto Sans JP"),
        (rwml_fonts::noto_sans_arabic_subset(), "Vazirmatn"),
        (font_test_data::NOTO_COLOR_EMOJI_FLAGS, "Noto Color Emoji"),
        (font_test_data::TINOS_SUBSET, "Tinos"),
    ] {
        fonts.register_face(
            Arc::<[u8]>::from(bytes),
            jlreq::FontFaceOptions::new(family, FontStyle::NORMAL).with_index(0),
        )?;
    }
    Ok(fonts)
}

/// The three faces `tests/workload.rs` registers, in its order.
fn workload_fonts() -> Result<FontLibrary, BehaviorError> {
    let mut fonts = FontLibrary::new();
    for (bytes, family) in [
        (font_test_data::NOTO_SANS_JP_CFF, "Noto Sans JP"),
        (rwml_fonts::noto_sans_arabic_subset(), "Vazirmatn"),
        (font_test_data::TINOS_SUBSET, "Tinos"),
    ] {
        fonts.register_face(
            Arc::<[u8]>::from(bytes),
            jlreq::FontFaceOptions::new(family, FontStyle::NORMAL).with_index(0),
        )?;
    }
    Ok(fonts)
}

/// The one face an example is handed on its command line, registered as the example registers it.
pub(crate) fn example_font() -> Result<FontLibrary, BehaviorError> {
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))?;
    Ok(fonts)
}

/// Every item this module contributes.
pub(crate) fn collect(corpus: &mut Corpus) -> Result<(), BehaviorError> {
    core_traces(corpus)?;
    facade_traces(corpus)?;
    workloads(corpus)?;
    core_examples(corpus)?;
    facade_examples(corpus)?;
    benchmark(corpus)?;
    Ok(())
}

/// One core paragraph composed untraced and traced: the layout or refusal, then the reasoning.
pub(crate) fn core_item(
    paragraph: &Paragraph,
    style: &Style,
    categories: CoreCategories,
) -> Record {
    let mut record = Record::new();
    match jlreq_core::compose(paragraph, style) {
        Ok(layout) => lock::core_layout(&mut record, &layout),
        Err(error) => lock::core_refusal(&mut record, &error),
    }
    let mut trace = Trace::with_categories(categories);
    let traced = jlreq_core::compose_traced(paragraph, style, &mut trace);
    record.label("core-trace");
    record.flag(traced.is_ok());
    record.text(&trace.to_string());
    record
}

/// One document laid out untraced and traced with a fresh engine each: the layout or refusal, then the reasoning.
fn document_item(
    document: &Document,
    fonts: &FontLibrary,
    options: &LayoutOptions,
    mut trace: DocumentTrace,
) -> Result<Record, BehaviorError> {
    let mut record = Record::new();
    let untraced = LayoutEngine::new().layout_document(document, fonts, options.clone());
    facade::outcome(&mut record, &untraced)?;
    let traced = LayoutEngine::new().layout_document_traced(
        document,
        jlreq::LayoutContext::new(fonts, options.clone()),
        &mut trace,
    );
    record.flag(traced.is_ok());
    facade::trace(&mut record, &trace);
    Ok(record)
}

/// A shaped text of one cluster per character, each an em wide, as the core goldens build it.
fn shaped(source: &str, frame: Frame) -> Result<ShapedText, InputError> {
    let clusters = source.char_indices().map(|(start, character)| {
        Cluster::new(
            start..start.saturating_add(character.len_utf8()),
            jlreq_core::InlineExtent::from_units(1_000),
        )
    });
    ShapedText::new(source, Size::square(1_000)?, frame, clusters)
}

/// A break at every character boundary.
fn every_boundary(source: &str) -> impl Iterator<Item = Break> + '_ {
    source
        .char_indices()
        .skip(1)
        .map(|(offset, _)| Break::allowed(offset))
}

/// A plain paragraph breakable everywhere.
fn plain(source: &str, extent: i32, mode: CoreWritingMode) -> Result<Paragraph, InputError> {
    Paragraph::builder(
        shaped(source, Frame::FullEm)?,
        jlreq_core::InlineExtent::from_units(extent),
    )
    .breaks(every_boundary(source))
    .writing_mode(mode)
    .build()
}

/// The seventeen scenarios of `crates/jlreq-core/tests/trace_goldens.rs`.
fn core_traces(corpus: &mut Corpus) -> Result<(), BehaviorError> {
    plain_core_traces(corpus)?;
    construct_core_traces(corpus)
}

fn ruby_trace_paragraph() -> Result<Paragraph, InputError> {
    let ruby_source = "日本語組版";
    Paragraph::builder(
        shaped(ruby_source, Frame::FullEm)?,
        jlreq_core::InlineExtent::from_units(2_000),
    )
    .constructs([Construct::ruby(Ruby::new(
        jlreq_core::RubyKind::Mono,
        0..3,
        shaped("にほ", Frame::FullEm)?,
        [RubyRun::new(0..3, 0..6)],
    )?)])
    .breaks(every_boundary(ruby_source))
    .build()
}

fn classification_trace_paragraph() -> Result<Paragraph, InputError> {
    Paragraph::builder(
        shaped("日、本語ルビ", Frame::FullEm)?,
        jlreq_core::InlineExtent::from_units(12_000),
    )
    .constructs([Construct::ruby(Ruby::new(
        jlreq_core::RubyKind::Mono,
        12..18,
        shaped("るび", Frame::FullEm)?,
        [RubyRun::new(12..15, 0..3), RubyRun::new(15..18, 3..6)],
    )?)])
    .breaks([
        Break::allowed(3),
        Break::allowed(6),
        Break::allowed(9),
        Break::allowed(12),
    ])
    .build()
}

fn warichu_trace_paragraph() -> Result<Paragraph, InputError> {
    Paragraph::builder(
        shaped("本文（注記）本文", Frame::FullEm)?,
        jlreq_core::InlineExtent::from_units(6_000),
    )
    .constructs([Construct::warichu(6..18)])
    .breaks([
        Break::allowed(3),
        Break::allowed(6),
        Break::allowed(18),
        Break::allowed(21),
    ])
    .build()
}

fn furiwake_trace_paragraph() -> Result<Paragraph, InputError> {
    Paragraph::builder(
        shaped("前振分ける文字後", Frame::FullEm)?,
        jlreq_core::InlineExtent::from_units(6_000),
    )
    .constructs([Construct::furiwake(
        3..21,
        2,
        jlreq_core::BlockExtent::from_units(100),
    )])
    .breaks([Break::allowed(3), Break::allowed(12), Break::allowed(21)])
    .build()
}

fn tcy_trace_paragraph() -> Result<Paragraph, InputError> {
    Paragraph::builder(
        shaped("第12章", Frame::FullEm)?,
        jlreq_core::InlineExtent::from_units(6_000),
    )
    .constructs([Construct::tate_chu_yoko(3..5)])
    .writing_mode(CoreWritingMode::VerticalRl)
    .breaks([Break::allowed(3), Break::allowed(5)])
    .build()
}

fn tab_trace_paragraph() -> Result<Paragraph, InputError> {
    let tab_source = "前\t後\t末";
    Paragraph::builder(
        shaped(tab_source, Frame::FullEm)?,
        jlreq_core::InlineExtent::from_units(12_000),
    )
    .tab_stops([
        CoreTabStop::new(
            jlreq_core::InlineExtent::from_units(3_000),
            CoreTabAlignment::Start,
        )?,
        CoreTabStop::new(
            jlreq_core::InlineExtent::from_units(7_000),
            CoreTabAlignment::End,
        )?,
    ])
    .breaks(every_boundary(tab_source))
    .build()
}

fn widow_trace_paragraph() -> Result<Paragraph, InputError> {
    let widow_source = "日本語組版処理の要件を読む";
    Paragraph::builder(
        shaped(widow_source, Frame::FullEm)?,
        jlreq_core::InlineExtent::from_units(4_000),
    )
    .breaks(every_boundary(widow_source))
    .widow(CoreWidow::MinimumClusters(3))
    .build()
}

fn ornament_trace_paragraph() -> Result<Paragraph, InputError> {
    Paragraph::builder(
        shaped("圏点合印上付", Frame::FullEm)?,
        jlreq_core::InlineExtent::from_units(12_000),
    )
    .constructs([
        Construct::emphasis_dots(0..6, '\u{fe45}'),
        Construct::reference_mark(6..12, shaped("注", Frame::FullEm)?),
        Construct::script(12..18, shaped("2", Frame::Proportional)?),
    ])
    .breaks([Break::allowed(6), Break::allowed(12)])
    .build()
}

fn jidori_trace_paragraph() -> Result<Paragraph, InputError> {
    Paragraph::builder(
        shaped("前中央後", Frame::FullEm)?,
        jlreq_core::InlineExtent::from_units(12_000),
    )
    .constructs([Construct::jidori(3..9, 4)])
    .breaks([Break::allowed(3), Break::allowed(9)])
    .build()
}

fn plain_core_traces(corpus: &mut Corpus) -> Result<(), BehaviorError> {
    let horizontal = CoreWritingMode::HorizontalTb;
    let default = CoreCategories::DEFAULT;
    let scenarios = [
        (
            "horizontal-plain",
            plain("日本語組版処理の要件", 3_000, horizontal)?,
            Style::default(),
            default,
        ),
        (
            "vertical-plain",
            plain("日本語組版処理の要件", 3_000, CoreWritingMode::VerticalRl)?,
            Style::default(),
            default,
        ),
        (
            "single-line",
            plain("日本語組版", 60_000, horizontal)?,
            Style::default(),
            default,
        ),
        (
            "punctuation-mojikumi",
            plain("日、本。語（版）字", 2_500, horizontal)?,
            Style::book_2020(),
            default.with(CoreCategories::SPACING),
        ),
        (
            "kinsoku-refusal",
            plain("あ（い）う（え）お", 2_000, horizontal)?,
            Style::default(),
            default.with(CoreCategories::KINSOKU),
        ),
        (
            "search-candidates",
            plain("日本語組版処理", 2_000, horizontal)?,
            Style::default(),
            CoreCategories::ALL,
        ),
        (
            "mixed-script",
            plain("和文Latin和文", 2_500, horizontal)?,
            Style::default(),
            default,
        ),
        (
            "hanging-punctuation",
            plain("あいう、えおか、きくけ、こ", 3_000, horizontal)?,
            Style::book_2020(),
            default,
        ),
    ];
    for (name, paragraph, style, categories) in scenarios {
        corpus.item(
            format!("trace/core/{name}"),
            core_item(&paragraph, &style, categories),
        )?;
    }
    Ok(())
}

fn construct_core_traces(corpus: &mut Corpus) -> Result<(), BehaviorError> {
    let default = CoreCategories::DEFAULT;
    let scenarios = [
        (
            "mono-ruby",
            ruby_trace_paragraph()?,
            Style::default(),
            default,
        ),
        (
            "warichu",
            warichu_trace_paragraph()?,
            Style::default(),
            default,
        ),
        (
            "furiwake",
            furiwake_trace_paragraph()?,
            Style::default(),
            default,
        ),
        (
            "tate-chu-yoko",
            tcy_trace_paragraph()?,
            Style::default(),
            default.with(CoreCategories::PLACE_CLUSTERS),
        ),
        (
            "classification",
            classification_trace_paragraph()?,
            Style::default(),
            CoreCategories::CLASSIFY.with(CoreCategories::TRIM),
        ),
        (
            "tab-stops",
            tab_trace_paragraph()?,
            Style::default(),
            default.with(CoreCategories::TABS),
        ),
        (
            "widow",
            widow_trace_paragraph()?,
            Style::default(),
            default.with(CoreCategories::WIDOW),
        ),
        (
            "ornaments",
            ornament_trace_paragraph()?,
            Style::default(),
            default.with(CoreCategories::ORNAMENT),
        ),
        (
            "jidori",
            jidori_trace_paragraph()?,
            Style::default(),
            default.with(CoreCategories::JIDORI),
        ),
    ];
    for (name, paragraph, style, categories) in scenarios {
        corpus.item(
            format!("trace/core/{name}"),
            core_item(&paragraph, &style, categories),
        )?;
    }
    Ok(())
}

/// The ten scenarios of `crates/jlreq/tests/document_trace.rs`.
fn facade_traces(corpus: &mut Corpus) -> Result<(), BehaviorError> {
    let fonts = fixture_fonts()?;
    let scenarios = plain_facade_traces()?
        .into_iter()
        .chain(constructed_facade_traces()?);
    for (name, document, options, categories, core_categories) in scenarios {
        corpus.item(
            format!("trace/facade/{name}"),
            document_item(
                &document,
                &fonts,
                &options,
                DocumentTrace::with_categories(categories, core_categories),
            )?,
        )?;
    }
    Ok(())
}

type FacadeTraceCase = (
    &'static str,
    Document,
    LayoutOptions,
    Categories,
    CoreCategories,
);

fn plain_facade_traces() -> Result<[FacadeTraceCase; 5], BehaviorError> {
    let default = CoreCategories::DEFAULT;
    let none = CoreCategories::NONE;
    let plain = || DocumentBuilder::new("日本語の組版、その理由。").build();
    Ok([
        (
            "horizontal-plain",
            plain()?,
            LayoutOptions::try_new(120.0, 16.0)?,
            Categories::ALL,
            default,
        ),
        (
            "vertical-plain",
            plain()?,
            LayoutOptions::try_new(120.0, 16.0)?.with_writing_mode(WritingMode::VerticalRl),
            Categories::ALL,
            default,
        ),
        (
            "paragraphs",
            DocumentBuilder::new("最初の段落。\n\n最後の段落。").build()?,
            LayoutOptions::try_new(120.0, 16.0)?,
            Categories::ALL,
            none,
        ),
        (
            "face-fallback",
            DocumentBuilder::new("日本A\u{628}🇪🇨").build()?,
            LayoutOptions::try_new(200.0, 16.0)?,
            Categories::FACES
                .with(Categories::RUNS)
                .with(Categories::ITEMIZE),
            none,
        ),
        (
            "bidi-run",
            DocumentBuilder::new(
                "\u{628}\u{627}\u{644}\u{639}\u{631}\u{628}\u{64a}\u{629} and Latin",
            )
            .build()?,
            LayoutOptions::try_new(200.0, 16.0)?.with_base_direction(BaseDirection::RightToLeft),
            Categories::ITEMIZE.with(Categories::RUNS),
            none,
        ),
    ])
}

fn constructed_facade_traces() -> Result<[FacadeTraceCase; 5], BehaviorError> {
    let default = CoreCategories::DEFAULT;
    let mut ruby = DocumentBuilder::new("日本語に振り仮名。");
    ruby.group_ruby(0..9, "にほんご")?;
    let mut constructs = DocumentBuilder::new("注釈12と割注。");
    constructs.tate_chu_yoko(6..8)?;
    constructs.warichu(11..17)?;
    let mut shared_space = DocumentBuilder::new("日本語Aと縦中横12。");
    shared_space.tate_chu_yoko(22..24)?;
    let mut breaks = DocumentBuilder::new("日本語テキストの改行機会");
    breaks.mandatory_break(15)?;
    breaks.discretionary_break(21)?;
    Ok([
        (
            "ruby",
            ruby.build()?,
            LayoutOptions::try_new(160.0, 16.0)?,
            Categories::ALL,
            default,
        ),
        (
            "breaks",
            breaks.build()?,
            LayoutOptions::try_new(120.0, 16.0)?,
            Categories::BREAKS.with(Categories::PARAGRAPHS),
            CoreCategories::SEARCH,
        ),
        (
            "tight-measure",
            DocumentBuilder::new("日本語、その組版。").build()?,
            LayoutOptions::try_new(40.0, 16.0)?,
            Categories::PARAGRAPHS.with(Categories::BREAKS),
            default,
        ),
        (
            "shared-space",
            shared_space.build()?,
            LayoutOptions::try_new(165.0, 16.0)?.with_writing_mode(WritingMode::VerticalRl),
            Categories::PLACEMENT.with(Categories::PARAGRAPHS),
            default.with(CoreCategories::PLACE_CLUSTERS),
        ),
        (
            "constructs",
            constructs.build()?,
            LayoutOptions::try_new(160.0, 16.0)?.with_writing_mode(WritingMode::VerticalRl),
            Categories::PARAGRAPHS,
            default.with(CoreCategories::PLACE_CLUSTERS),
        ),
    ])
}

/// The five shapes of `crates/jlreq/tests/workload.rs`, traced in every category as that test traces them.
fn workloads(corpus: &mut Corpus) -> Result<(), BehaviorError> {
    let fonts = workload_fonts()?;

    let mut constructs = DocumentBuilder::new(
        "東京都割注の中身振分け段\n圏点圏点合印上付き下付き字取り12\t数式の後",
    );
    constructs.mandatory_break(36)?;
    constructs.ruby(
        0..9,
        "とうきょうと",
        jlreq::RubyOptions::new(RubyKind::Group),
    )?;
    constructs.warichu(9..24)?;
    constructs.furiwake(24..36, 3, 1.5)?;
    constructs.emphasis_dots(37..49, '﹅')?;
    constructs.reference_mark(49..55, "※")?;
    constructs.script(55..64, "ちゅう", ScriptPosition::Superscript)?;
    constructs.script(64..73, "した", ScriptPosition::Subscript)?;
    constructs.jidori(73..82, 4)?;
    constructs.tate_chu_yoko(82..84)?;
    constructs.formula(85..91)?;

    let span_text = "日本語ABC".repeat(24);
    let mut spans = DocumentBuilder::new(span_text.clone());
    let mut at = 0;
    let mut alternate = false;
    while at < span_text.len() {
        let end = span_text[at..]
            .char_indices()
            .nth(1)
            .map_or(span_text.len(), |(offset, _)| at.saturating_add(offset));
        let family = if alternate { "Tinos" } else { "Noto Sans JP" };
        spans.span(at..end, SpanStyle::plain().with_family(family))?;
        alternate = !alternate;
        at = end;
    }

    let shapes = [
        (
            "prose.japanese",
            DocumentBuilder::new("日本語組版では、行長と約物の間隔を整える。".repeat(16))
                .build()?,
            LayoutOptions::try_new(320.0, 16.0)?.with_alignment(Alignment::Justify),
        ),
        (
            "prose.mixed-direction",
            DocumentBuilder::new("日本語 abc \u{645}\u{631}\u{62d}\u{628}\u{627} ".repeat(12))
                .build()?,
            LayoutOptions::try_new(320.0, 16.0)?.with_base_direction(BaseDirection::Auto),
        ),
        (
            "constructs.vertical",
            constructs.build()?,
            LayoutOptions::try_new(240.0, 16.0)?
                .with_writing_mode(WritingMode::VerticalRl)
                .with_tab_stops([TabStop::try_new(80.0, TabAlignment::Character('。'))?]),
        ),
        (
            "spans.one-per-character",
            spans.build()?,
            LayoutOptions::try_new(320.0, 16.0)?,
        ),
        (
            "prose.tight-measure",
            DocumentBuilder::new("日本語組版では、約物の間隔を整える。".repeat(12)).build()?,
            LayoutOptions::try_new(84.0, 16.0)?.with_alignment(Alignment::Justify),
        ),
    ];
    for (name, document, options) in shapes {
        corpus.item(
            format!("workload/{name}"),
            document_item(
                &document,
                &fonts,
                &options,
                DocumentTrace::with_categories(Categories::ALL, CoreCategories::ALL),
            )?,
        )?;
    }
    Ok(())
}

/// A paragraph of one em-wide cluster per character, as the core examples build it.
fn example_paragraph(
    source: &str,
    extent: i32,
    breaks: bool,
    mode: CoreWritingMode,
) -> Result<Paragraph, InputError> {
    let breaks: Vec<Break> = if breaks {
        every_boundary(source).collect()
    } else {
        Vec::new()
    };
    Paragraph::builder(
        shaped(source, Frame::FullEm)?,
        jlreq_core::InlineExtent::from_units(extent),
    )
    .breaks(breaks)
    .writing_mode(mode)
    .build()
}

/// The inputs of `crates/jlreq-core/examples/`.
fn core_examples(corpus: &mut Corpus) -> Result<(), BehaviorError> {
    let horizontal = CoreWritingMode::HorizontalTb;
    corpus.item(
        "example/core/minimal".to_owned(),
        core_item(
            &example_paragraph("日本語組版", 4_000, true, horizontal)?,
            &Style::book_2020(),
            CoreCategories::DEFAULT,
        ),
    )?;
    corpus.item(
        "example/core/vertical".to_owned(),
        core_item(
            &example_paragraph("縦A", 4_000, false, CoreWritingMode::VerticalRl)?,
            &Style::jlreq_2020(),
            CoreCategories::DEFAULT,
        ),
    )?;

    let first = example_paragraph("日本", 4_000, false, horizontal)?;
    let second = example_paragraph("組版", 4_000, false, horizontal)?;
    let mut composer = Composer::new();
    let mut record = Record::new();
    for (paragraph, style) in [(&first, Style::jlreq_2020()), (&second, Style::book_2020())] {
        match composer.compose(paragraph, &style) {
            Ok(layout) => lock::core_layout(&mut record, &layout),
            Err(error) => lock::core_refusal(&mut record, &error),
        }
    }
    composer.set_limits(CompositionLimits::default().with_max_clusters(1));
    match composer.compose(&first, &Style::jlreq_2020()) {
        Ok(layout) => lock::core_layout(&mut record, &layout),
        Err(error) => lock::core_refusal(&mut record, &error),
    }
    composer.set_limits(CompositionLimits::default());
    match composer.compose(&first, &Style::jlreq_2020()) {
        Ok(layout) => lock::core_layout(&mut record, &layout),
        Err(error) => lock::core_refusal(&mut record, &error),
    }
    corpus.item("example/core/composer".to_owned(), record)?;
    Ok(())
}

/// A layout of plain text with the example's one face.
fn text_item(text: &str, options: LayoutOptions) -> Result<Record, BehaviorError> {
    let mut record = Record::new();
    facade::outcome(&mut record, &jlreq::layout(text, &example_font()?, options))?;
    Ok(record)
}

/// A layout of a document with the example's one face.
fn document_layout(document: &Document, options: LayoutOptions) -> Result<Record, BehaviorError> {
    let mut record = Record::new();
    facade::outcome(
        &mut record,
        &jlreq::layout_document(document, &example_font()?, options),
    )?;
    Ok(record)
}

/// The inputs of `crates/jlreq/examples/`, each laid out with the fixture face the example is run against.
fn facade_examples(corpus: &mut Corpus) -> Result<(), BehaviorError> {
    let fonts = example_font()?;

    corpus.item(
        "example/facade/quick_start".to_owned(),
        text_item(
            "日本語組版 — draw-ready glyphs",
            LayoutOptions::try_new(240.0, 16.0)?,
        )?,
    )?;

    let mut document = DocumentBuilder::new("漢字12 注記 割注 振分け 字取り * H2O x+y");
    document.group_ruby(0..6, "かんじ")?;
    document.tate_chu_yoko(6..8)?;
    document.emphasis_dots(9..15, '・')?;
    document.warichu(16..22)?;
    document.furiwake(23..32, 2, 1.0)?;
    document.jidori(33..42, 4)?;
    document.reference_mark(43..44, "※")?;
    document.script(45..48, "2", ScriptPosition::Subscript)?;
    document.formula(49..52)?;
    corpus.item(
        "example/facade/document".to_owned(),
        document_layout(&document.build()?, LayoutOptions::try_new(240.0, 16.0)?)?,
    )?;

    for (name, mode) in [
        ("horizontal", WritingMode::HorizontalTb),
        ("vertical", WritingMode::VerticalRl),
    ] {
        corpus.item(
            format!("example/facade/vertical/{name}"),
            text_item(
                "縦書きとLatin混在の例",
                LayoutOptions::try_new(200.0, 16.0)?.with_writing_mode(mode),
            )?,
        )?;
    }

    diagnostic_example(corpus, &fonts)?;
    editing_example(corpus, &fonts)?;
    explain_example(corpus, &fonts)?;
    fallback_example(corpus)?;
    paragraph_style_example(corpus)?;
    policy_examples(corpus)?;
    replay_example(corpus, &fonts)?;
    rendering_examples(corpus)
}

fn diagnostic_example(corpus: &mut Corpus, fonts: &FontLibrary) -> Result<(), BehaviorError> {
    {
        let mut engine = LayoutEngine::new();
        let mut record = Record::new();
        let mut missing = DocumentBuilder::new("covered \u{10ffff}");
        missing.span(0..7, SpanStyle::plain().with_family("No Such Family"))?;
        let laid_out = engine.layout_document(
            &missing.build()?,
            fonts,
            LayoutOptions::try_new(240.0, 16.0)?,
        );
        facade::outcome(&mut record, &laid_out)?;
        let starved = LayoutOptions::try_new(240.0, 16.0)?
            .with_limits(ResourceLimits::default().with_max_glyphs(1));
        facade::outcome(&mut record, &engine.layout("組版", fonts, starved))?;
        let recovered = engine.layout("組版", fonts, LayoutOptions::try_new(240.0, 16.0)?);
        facade::outcome(&mut record, &recovered)?;
        corpus.item("example/facade/diagnostics".to_owned(), record)?;
    }

    Ok(())
}

fn editing_example(corpus: &mut Corpus, fonts: &FontLibrary) -> Result<(), BehaviorError> {
    {
        let text = "これは日本語の文章です。ルビ付きの漢字もあります。";
        let mut editing = DocumentBuilder::new(text);
        let kanji = text.find("漢字").ok_or("the editing example's substring")?;
        editing.group_ruby(kanji..kanji.saturating_add(6), "かんじ")?;
        let mut record = Record::new();
        let laid_out = jlreq::layout_document(
            &editing.build()?,
            fonts,
            LayoutOptions::try_new(160.0, 16.0)?,
        );
        facade::outcome(&mut record, &laid_out)?;
        if let Ok(layout) = &laid_out {
            match layout.hit_test_xy(40.0, 8.0) {
                Ok(hit) => record.count(hit.byte_offset()),
                Err(error) => facade::error(&mut record, &error),
            }
        }
        corpus.item("example/facade/editing".to_owned(), record)?;
    }

    Ok(())
}

fn explain_example(corpus: &mut Corpus, fonts: &FontLibrary) -> Result<(), BehaviorError> {
    {
        let explained = "日本語の組版、その理由。\n二つ目の段落。";
        let mut record = Record::new();
        let mut engine = LayoutEngine::new();
        let runs = [
            (
                explained,
                240.0,
                DocumentTrace::new(),
                ResourceLimits::default(),
            ),
            (
                explained,
                240.0,
                DocumentTrace::with_categories(Categories::FACES, CoreCategories::NONE),
                ResourceLimits::default(),
            ),
            ("組版", 4.0, DocumentTrace::new(), ResourceLimits::default()),
            (
                "組版",
                240.0,
                DocumentTrace::new(),
                ResourceLimits::default().with_max_glyphs(1),
            ),
        ];
        for (text, extent, mut trace, limits) in runs {
            let options = LayoutOptions::try_new(extent, 16.0)?.with_limits(limits);
            let laid_out =
                engine.layout_traced(text, jlreq::LayoutContext::new(fonts, options), &mut trace);
            facade::outcome(&mut record, &laid_out)?;
            facade::trace(&mut record, &trace);
        }
        corpus.item("example/facade/explain".to_owned(), record)?;
    }

    Ok(())
}

fn fallback_example(corpus: &mut Corpus) -> Result<(), BehaviorError> {
    {
        let mut fallback_fonts = example_font()?;
        let primary = fallback_fonts
            .fonts()
            .first()
            .map(|font| font.id().clone())
            .ok_or("the fallback example's primary face")?;
        fallback_fonts.set_primary(&primary)?;
        fallback_fonts.set_fallback_order([&primary, &primary])?;
        let family = fallback_fonts
            .get(&primary)
            .map(|font| font.family().to_owned())
            .ok_or("the fallback example's family")?;
        let mut fallback = DocumentBuilder::new("日本語とLatinの混植");
        fallback.span(0..9, SpanStyle::plain().with_family(&family))?;
        let mut record = Record::new();
        record.text(&family);
        facade::outcome(
            &mut record,
            &jlreq::layout_document(
                &fallback.build()?,
                &fallback_fonts,
                LayoutOptions::try_new(320.0, 16.0)?,
            ),
        )?;
        corpus.item("example/facade/fallback".to_owned(), record)?;
    }

    Ok(())
}

fn paragraph_style_example(corpus: &mut Corpus) -> Result<(), BehaviorError> {
    let heading = "組版の見出し";
    let body = "本文の段落は一文字下げから始まり、行末の孤立を避けます。";
    let quote = "引用は狭い版面で組まれます。";
    let styled = format!("{heading}\n{body}\n{quote}");
    let body_start = heading.len().saturating_add(1);
    let body_range = body_start..body_start.saturating_add(body.len());
    let quote_range = body_range.end.saturating_add(1)..styled.len();
    let mut paragraphs = DocumentBuilder::new(&styled);
    paragraphs.paragraph_style(
        0..heading.len(),
        ParagraphStyle::new().with_alignment(Alignment::Center),
    )?;
    paragraphs.paragraph_style(
        body_range,
        ParagraphStyle::new()
            .with_first_line_indent(16.0)?
            .with_widow(Widow::MinimumClusters(2)),
    )?;
    paragraphs.paragraph_style(quote_range, ParagraphStyle::new().with_line_extent(200.0)?)?;
    corpus.item(
        "example/facade/paragraph_styles".to_owned(),
        document_layout(&paragraphs.build()?, LayoutOptions::try_new(320.0, 16.0)?)?,
    )?;

    Ok(())
}

fn policy_examples(corpus: &mut Corpus) -> Result<(), BehaviorError> {
    for (name, style) in [
        ("jlreq_2020", Style::jlreq_2020()),
        ("book_2020", Style::book_2020()),
        ("magazine_2020", Style::magazine_2020()),
        ("newspaper_2020", Style::newspaper_2020()),
        ("jis_reading_2020", Style::jis_reading_2020()),
    ] {
        corpus.item(
            format!("example/facade/policy/{name}"),
            text_item(
                "「組版とは、」——文字を、行に、頁に、整えることです。！？",
                LayoutOptions::try_new(160.0, 16.0)?.with_style(style),
            )?,
        )?;
    }

    Ok(())
}

fn rendering_examples(corpus: &mut Corpus) -> Result<(), BehaviorError> {
    let mut svg = DocumentBuilder::new("日本語組版の座標系\n漢字と12と割注。");
    svg.group_ruby(0..9, "にほんご")?;
    svg.tate_chu_yoko(37..39)?;
    svg.warichu(42..48)?;
    let svg = svg.build()?;
    let options = LayoutOptions::try_new(180.0, 24.0)?.with_line_gap(8.0)?;
    for (name, case_options) in [
        ("horizontal", options.clone()),
        (
            "vertical",
            options.clone().with_writing_mode(WritingMode::VerticalRl),
        ),
        (
            "condensed",
            options.with_ruby_scale(jlreq::RubyScale::THIRD),
        ),
    ] {
        corpus.item(
            format!("example/facade/render_svg/{name}"),
            document_layout(&svg, case_options)?,
        )?;
    }

    let mut rounded_scale = DocumentBuilder::new("字漢");
    rounded_scale.span(
        0..3,
        SpanStyle::plain().with_scale(jlreq::GlyphScale::try_new(0.5, 1.0)?),
    )?;
    rounded_scale.group_ruby(3..6, "か")?;
    corpus.item(
        "rounding/em-scale-resolution".to_owned(),
        document_layout(
            &rounded_scale.build()?,
            LayoutOptions::try_new(128.0, 16.015_625)?.with_ruby_scale(jlreq::RubyScale::THIRD),
        )?,
    )?;
    Ok(())
}

/// `crates/jlreq/examples/replay_bundle.rs`: the bundle written, read back, replayed, and shrunk.
fn replay_example(corpus: &mut Corpus, fonts: &FontLibrary) -> Result<(), BehaviorError> {
    let mut builder = DocumentBuilder::new("東京都の組版。\n本当ですか？そうです。");
    builder.mandatory_break("東京都の組版。".len())?;
    builder.ruby(
        0..9,
        "とうきょうと",
        jlreq::RubyOptions::new(RubyKind::Group),
    )?;
    let document = builder.build()?;
    let options = LayoutOptions::try_new(160.0, 16.0)?.with_writing_mode(WritingMode::VerticalRl);

    let mut record = Record::new();
    let written = replay::write(&document, &options, fonts);
    record.text(&written);
    let read = replay::read(&written)?;
    facade::bundle(&mut record, &read, fonts)?;
    let wanted = |held: &replay::Bundle| {
        held.replay(fonts)
            .is_ok_and(|layout| layout.lines().len() > 1)
    };
    record.flag(wanted(&read));
    if wanted(&read) {
        let shrunk = replay::shrink(&read, wanted);
        record.count(shrunk.tried());
        record.count(shrunk.kept());
        record.count(shrunk.rounds());
        record.flag(shrunk.is_exhausted());
        facade::bundle(&mut record, shrunk.bundle(), fonts)?;
    }
    corpus.item("example/facade/replay_bundle".to_owned(), record)?;
    Ok(())
}

/// How many clusters the benchmark's two core paragraphs are recorded at.
///
/// The benchmark composes them at ten thousand and at one thousand, which are sizes for timing a release build and take seconds each in the debug build every test runs in.
/// Both paragraphs are one character repeated, every line of them the same decision as the line before, so ten lines of each reach every decision the full length does.
const CORE_CLUSTERS: usize = 200;

/// The inputs of `crates/jlreq/examples/benchmark.rs`, one item per measured case, the two core paragraphs at [`CORE_CLUSTERS`].
fn benchmark(corpus: &mut Corpus) -> Result<(), BehaviorError> {
    let fonts = fixture_fonts()?;
    let plain = "日本語組版では、行長と約物の間隔を整える。".repeat(64);
    let bidi = "日本語 abc \u{645}\u{631}\u{62d}\u{628}\u{627} 🇪🇨 ".repeat(48);
    let span_text = "日本語ABC".repeat(96);
    let complex = complex_document(32)?;
    let cases = [
        (
            "japanese",
            DocumentBuilder::new(plain).build()?,
            LayoutOptions::try_new(640.0, 16.0)?,
        ),
        (
            "bidi-fallback",
            DocumentBuilder::new(bidi).build()?,
            LayoutOptions::try_new(640.0, 18.0)?.with_base_direction(BaseDirection::Auto),
        ),
        (
            "many-spans",
            many_span_document(&span_text)?,
            LayoutOptions::try_new(640.0, 16.0)?,
        ),
        (
            "horizontal-multiparagraph",
            complex.clone(),
            LayoutOptions::try_new(320.0, 18.0)?.with_line_gap(3.0)?,
        ),
        (
            "vertical-constructs",
            complex,
            LayoutOptions::try_new(640.0, 18.0)?
                .with_writing_mode(WritingMode::VerticalRl)
                .with_tab_width(4)?,
        ),
    ];
    for (name, document, options) in cases {
        corpus.item(
            format!("example/facade/benchmark/{name}"),
            document_layout_with(&document, &fonts, options)?,
        )?;
    }

    let mut variable = FontLibrary::new();
    variable.register_face(
        Arc::<[u8]>::from(font_test_data::VAZIRMATN_VAR),
        jlreq::FontFaceOptions::new("Vazirmatn", FontStyle::NORMAL).with_index(0),
    )?;
    let variable_options = LayoutOptions::try_new(640.0, 18.0)?.with_variation(
        FontVariation::try_new(OpenTypeTag::try_new("wght")?, 500.0)?,
    );
    corpus.item(
        "example/facade/benchmark/variable-runs".to_owned(),
        document_layout_with(
            &variable_span_document(&"variable ".repeat(128))?,
            &variable,
            variable_options,
        )?,
    )?;

    benchmark_core(corpus)
}

fn benchmark_core(corpus: &mut Corpus) -> Result<(), BehaviorError> {
    let mut composer = Composer::new();
    for (name, constructs, limits) in [
        ("core-compose", false, CompositionLimits::DEFAULT),
        (
            "core-static-construct-index",
            true,
            CompositionLimits::DEFAULT.with_max_search_transitions(1_000_000_000),
        ),
    ] {
        composer.set_limits(limits);
        let mut record = Record::new();
        match composer.compose(
            &core_paragraph(CORE_CLUSTERS, constructs)?,
            &Style::default(),
        ) {
            Ok(layout) => lock::core_layout(&mut record, &layout),
            Err(error) => lock::core_refusal(&mut record, &error),
        }
        corpus.item(
            format!("example/facade/benchmark/{name}-{CORE_CLUSTERS}"),
            record,
        )?;
    }
    Ok(())
}

/// A layout of a document with a library of the caller's choosing.
fn document_layout_with(
    document: &Document,
    fonts: &FontLibrary,
    options: LayoutOptions,
) -> Result<Record, BehaviorError> {
    let mut record = Record::new();
    facade::outcome(
        &mut record,
        &LayoutEngine::new().layout_document(document, fonts, options),
    )?;
    Ok(record)
}

/// The benchmark's alternating Japanese and Latin spans, one character each.
fn many_span_document(text: &str) -> Result<Document, BehaviorError> {
    let mut boundaries: Vec<_> = text.char_indices().map(|(offset, _)| offset).collect();
    boundaries.push(text.len());
    let mut builder = DocumentBuilder::new(text);
    for ordinal in (0..boundaries.len().saturating_sub(1)).step_by(2) {
        let family = if ordinal.is_multiple_of(4) {
            "Noto Sans JP"
        } else {
            "Tinos"
        };
        if let Some((&start, &end)) = boundaries
            .get(ordinal)
            .zip(boundaries.get(ordinal.saturating_add(1)))
        {
            builder.span(start..end, SpanStyle::plain().with_family(family))?;
        }
    }
    Ok(builder.build()?)
}

/// The benchmark's alternating light and bold variation spans.
fn variable_span_document(text: &str) -> Result<Document, BehaviorError> {
    let segment = "variable ".len();
    let weight = OpenTypeTag::try_new("wght")?;
    let light = FontVariation::try_new(weight, 350.0)?;
    let bold = FontVariation::try_new(weight, 725.0)?;
    let mut builder = DocumentBuilder::new(text);
    for (ordinal, start) in (0..text.len()).step_by(segment).enumerate() {
        let variation = if ordinal.is_multiple_of(2) {
            light
        } else {
            bold
        };
        builder.span(
            start..start.saturating_add(segment),
            SpanStyle::plain().with_variation(variation),
        )?;
    }
    Ok(builder.build()?)
}

/// The benchmark's repeated segment of every construct kind.
fn complex_document(repetitions: usize) -> Result<Document, BehaviorError> {
    const SEGMENT: &str = "漢12強注式\t\n";
    let mut builder = DocumentBuilder::new(SEGMENT.repeat(repetitions));
    for repetition in 0..repetitions {
        let base = repetition.saturating_mul(SEGMENT.len());
        let size = if repetition.is_multiple_of(2) {
            30.0
        } else {
            22.0
        };
        builder.span(
            base..base.saturating_add(11),
            SpanStyle::plain().with_font_size(size)?,
        )?;
        builder.group_ruby(base..base.saturating_add(3), "かん")?;
        builder.tate_chu_yoko(base.saturating_add(3)..base.saturating_add(5))?;
        builder.emphasis_dots(base.saturating_add(5)..base.saturating_add(8), '・')?;
        builder.warichu(base.saturating_add(8)..base.saturating_add(11))?;
        builder.script(
            base.saturating_add(11)..base.saturating_add(14),
            "2",
            ScriptPosition::Superscript,
        )?;
    }
    Ok(builder.build()?)
}

/// The benchmark's core paragraph, with an emphasis construct on every twentieth cluster when asked for one.
fn core_paragraph(cluster_count: usize, with_constructs: bool) -> Result<Paragraph, BehaviorError> {
    let source = "日".repeat(cluster_count);
    let ranges: Vec<_> = source
        .char_indices()
        .map(|(start, character)| start..start.saturating_add(character.len_utf8()))
        .collect();
    let clusters = ranges
        .iter()
        .cloned()
        .map(|range| Cluster::new(range, jlreq_core::InlineExtent::from_units(1_000)));
    let shaped = ShapedText::new(source, Size::square(1_000)?, Frame::FullEm, clusters)?;
    let breaks = ranges
        .iter()
        .skip(1)
        .map(|range| Break::allowed(range.start));
    let constructs: Vec<_> = if with_constructs {
        ranges
            .iter()
            .step_by(20)
            .cloned()
            .map(|range| Construct::emphasis_dots(range, '・'))
            .collect()
    } else {
        Vec::new()
    };
    Ok(
        Paragraph::builder(shaped, jlreq_core::InlineExtent::from_units(20_000))
            .breaks(breaks)
            .constructs(constructs)
            .build()?,
    )
}
