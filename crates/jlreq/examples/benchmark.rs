// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Reproducible median-time smoke benchmarks for the complete layout stack.
//!
//! Run with `cargo run -p jlreq --release --example benchmark`.
//! Set `JLREQ_BENCH_SAMPLES` to an odd positive sample count when collecting a comparison; the default is nine measured samples after two warmups.
//!
//! **This is not the regression gate, and cannot be.** A median moves with the machine, so a job that compared one would either fail constantly or be tuned until it never fails —
//! and neither notices the change that makes the search weigh ten times as many arrangements while the wall clock on a fast laptop stays inside the noise.
//! `tests/workload.rs` is the gate: it counts the work itself, from the decision trace,
//! which is a function of the input and the code and of nothing else.
//! Read this for how long something takes; read that for whether it started doing more.

use std::{
    env,
    error::Error,
    fmt,
    hint::black_box,
    sync::Arc,
    time::{Duration, Instant},
};

use jlreq::{
    Affinity, BaseDirection, Document, DocumentBuilder, FontFaceOptions, FontLibrary, FontSize,
    FontStyle, FontVariation, LayoutEngine, LayoutError, LayoutOptions, LineExtent, OpenTypeTag,
    ScriptPosition, SpanStyle, WritingMode,
    core::{
        Break, Cluster, ComposeError, Composer, CompositionLimits, Construct, Frame, InputError,
        Paragraph, ShapedText, Size, Style,
    },
};

enum BenchmarkError {
    Layout(LayoutError),
    Input(InputError),
    Compose(ComposeError),
    EmptyCycle,
    MissingCycleValue,
    CountOverflow,
    NoSamples,
}

impl From<LayoutError> for BenchmarkError {
    fn from(error: LayoutError) -> Self {
        Self::Layout(error)
    }
}

impl From<InputError> for BenchmarkError {
    fn from(error: InputError) -> Self {
        Self::Input(error)
    }
}

impl From<ComposeError> for BenchmarkError {
    fn from(error: ComposeError) -> Self {
        Self::Compose(error)
    }
}

impl fmt::Display for BenchmarkError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Layout(error) => error.fmt(formatter),
            Self::Input(error) => error.fmt(formatter),
            Self::Compose(error) => error.fmt(formatter),
            Self::CountOverflow => {
                formatter.write_str("a benchmark count exceeds the address space")
            },
            Self::NoSamples => formatter.write_str("a median requires a sample"),
            Self::EmptyCycle => formatter.write_str("a benchmark value cycle is empty"),
            Self::MissingCycleValue => {
                formatter.write_str("a benchmark value index is outside its cycle")
            },
        }
    }
}

impl fmt::Debug for BenchmarkError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, formatter)
    }
}

impl Error for BenchmarkError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Layout(error) => Some(error),
            Self::Input(error) => Some(error),
            Self::Compose(error) => Some(error),
            Self::CountOverflow | Self::NoSamples | Self::EmptyCycle | Self::MissingCycleValue => {
                None
            },
        }
    }
}

fn main() -> Result<(), BenchmarkError> {
    let samples = sample_count();
    println!("jlreq median benchmark ({samples} measured samples, release recommended)");

    let fonts = fixture_fonts()?;
    let plain = "日本語組版では、行長と約物の間隔を整える。".repeat(64);
    let plain_options = LayoutOptions::new(LineExtent::try_new(640.0)?, FontSize::try_new(16.0)?);

    measure("layout.one-shot.japanese", samples, || {
        let layout = jlreq::layout(black_box(&plain), &fonts, plain_options.clone())?;
        Ok(layout.glyphs().count())
    })?;

    let mut engine = LayoutEngine::new();
    measure("layout.reused-engine.japanese", samples, || {
        let layout = engine.layout(black_box(&plain), &fonts, plain_options.clone())?;
        Ok(layout.glyphs().count())
    })?;

    let bidi = "日本語 abc مرحبا 🇪🇨 ".repeat(48);
    let bidi_options = LayoutOptions::new(LineExtent::try_new(640.0)?, FontSize::try_new(18.0)?)
        .with_base_direction(BaseDirection::Auto);
    measure("layout.reused-engine.bidi-fallback", samples, || {
        let layout = engine.layout(black_box(&bidi), &fonts, bidi_options.clone())?;
        Ok(layout.glyphs().count())
    })?;

    measure_span_layouts(samples, &mut engine, &fonts, &plain_options)?;
    measure_construct_layouts(samples, &mut engine, &fonts)?;
    measure_plain_queries(
        samples,
        &mut engine,
        &fonts,
        QuerySample {
            text: plain,
            options: plain_options,
        },
    )?;
    measure_bidi_queries(
        samples,
        &mut engine,
        &fonts,
        QuerySample {
            text: bidi,
            options: bidi_options,
        },
    )?;
    measure_core(samples)
}

fn measure_span_layouts(
    samples: usize,
    engine: &mut LayoutEngine,
    fonts: &FontLibrary,
    plain_options: &LayoutOptions,
) -> Result<(), BenchmarkError> {
    let span_text = "日本語ABC".repeat(96);
    measure("document.build.many-spans", samples, || {
        Ok(many_span_document(black_box(&span_text))?.text().len())
    })?;
    let span_document = many_span_document(&span_text)?;
    measure("layout.reused-engine.many-spans", samples, || {
        let layout =
            engine.layout_document(black_box(&span_document), fonts, plain_options.clone())?;
        Ok(layout.glyphs().count())
    })?;

    let variable_fonts = variable_fonts()?;
    let variable_text = "variable ".repeat(128);
    let variable_document = variable_span_document(&variable_text)?;
    let weight = FontVariation::try_new(OpenTypeTag::try_new("wght")?, 500.0)?;
    let variable_options =
        LayoutOptions::new(LineExtent::try_new(640.0)?, FontSize::try_new(18.0)?)
            .with_variation(weight);
    measure("layout.reused-engine.variable-runs", samples, || {
        let layout = engine.layout_document(
            black_box(&variable_document),
            &variable_fonts,
            variable_options.clone(),
        )?;
        Ok(layout.glyphs().map(|glyph| glyph.variations().len()).sum())
    })?;
    Ok(())
}

fn measure_construct_layouts(
    samples: usize,
    engine: &mut LayoutEngine,
    fonts: &FontLibrary,
) -> Result<(), BenchmarkError> {
    let complex_document = complex_document(32)?;
    let size = FontSize::try_new(18.0)?;
    let horizontal_options =
        LayoutOptions::new(LineExtent::try_new(320.0)?, size).with_line_gap(3.0)?;
    measure(
        "layout.reused-engine.horizontal-multiparagraph",
        samples,
        || {
            let layout = engine.layout_document(
                black_box(&complex_document),
                fonts,
                horizontal_options.clone(),
            )?;
            Ok(layout.lines().len())
        },
    )?;
    let vertical_options = LayoutOptions::new(LineExtent::try_new(640.0)?, size)
        .with_writing_mode(WritingMode::VerticalRl)
        .with_tab_width(4)?;
    measure("layout.reused-engine.vertical-constructs", samples, || {
        let layout = engine.layout_document(
            black_box(&complex_document),
            fonts,
            vertical_options.clone(),
        )?;
        Ok(layout.glyphs().count())
    })?;
    Ok(())
}

struct QuerySample {
    text: String,
    options: LayoutOptions,
}

fn measure_plain_queries(
    samples: usize,
    engine: &mut LayoutEngine,
    fonts: &FontLibrary,
    sample: QuerySample,
) -> Result<(), BenchmarkError> {
    let query_layout = engine.layout(&sample.text, fonts, sample.options)?;
    let points: Vec<_> = query_layout
        .lines()
        .iter()
        .map(jlreq::TextLine::origin)
        .collect();
    let boundaries: Vec<_> = sample
        .text
        .char_indices()
        .map(|(offset, _)| offset)
        .chain([sample.text.len()])
        .collect();
    measure("result.hit-caret-selection", samples, || {
        let mut observed = 0_usize;
        for (ordinal, point) in points.iter().enumerate() {
            let hit = query_layout.hit_test(black_box(*point));
            observed = observed
                .checked_add(hit.byte_offset())
                .ok_or(BenchmarkError::CountOverflow)?;
            let boundary = cyclic_value(&boundaries, ordinal)?;
            observed = observed
                .checked_add(usize::from(
                    query_layout
                        .caret_rect(black_box(boundary), Affinity::Downstream)
                        .is_some(),
                ))
                .ok_or(BenchmarkError::CountOverflow)?;
            let next = cyclic_value(
                &boundaries,
                ordinal
                    .checked_add(1)
                    .ok_or(BenchmarkError::CountOverflow)?,
            )?;
            let range = boundary.min(next)..boundary.max(next);
            observed = observed
                .checked_add(query_layout.selection_rects(black_box(range)).len())
                .ok_or(BenchmarkError::CountOverflow)?;
        }
        Ok(observed)
    })?;
    Ok(())
}

fn measure_bidi_queries(
    samples: usize,
    engine: &mut LayoutEngine,
    fonts: &FontLibrary,
    sample: QuerySample,
) -> Result<(), BenchmarkError> {
    let bidi_query_layout = engine.layout(&sample.text, fonts, sample.options)?;
    let bidi_points: Vec<_> = bidi_query_layout
        .glyphs()
        .take(256)
        .map(jlreq::GlyphPlacement::origin)
        .collect();
    let bidi_boundaries: Vec<_> = sample
        .text
        .char_indices()
        .map(|(offset, _)| offset)
        .chain([sample.text.len()])
        .collect();
    measure("result.bidi-hit-affinity-caret-selection", samples, || {
        let mut observed = 0_usize;
        for (ordinal, point) in bidi_points.iter().enumerate() {
            let hit = bidi_query_layout.hit_test(black_box(*point));
            observed = observed
                .checked_add(hit.byte_offset())
                .ok_or(BenchmarkError::CountOverflow)?;
            observed = observed
                .checked_add(usize::from(
                    bidi_query_layout
                        .caret_rect(hit.byte_offset(), hit.affinity())
                        .is_some(),
                ))
                .ok_or(BenchmarkError::CountOverflow)?;
            let start = cyclic_value(&bidi_boundaries, ordinal)?;
            let end = cyclic_value(
                &bidi_boundaries,
                ordinal
                    .checked_add(8)
                    .ok_or(BenchmarkError::CountOverflow)?,
            )?;
            observed = observed
                .checked_add(
                    bidi_query_layout
                        .selection_rects(black_box(start.min(end)..start.max(end)))
                        .len(),
                )
                .ok_or(BenchmarkError::CountOverflow)?;
        }
        Ok(observed)
    })?;
    Ok(())
}

fn measure_core(samples: usize) -> Result<(), BenchmarkError> {
    let regular = core_paragraph(10_000, false)?;
    let core_style = Style::default();
    measure("core.compose-fresh.10k", samples, || {
        Ok(jlreq::core::compose(black_box(&regular), &core_style)?
            .lines()
            .len())
    })?;

    let mut composer = Composer::new();
    measure("core.composer-reused.10k", samples, || {
        Ok(composer
            .compose(black_box(&regular), &core_style)?
            .lines()
            .len())
    })?;

    let static_constructs = core_paragraph(1_000, true)?;
    composer.set_limits(CompositionLimits::DEFAULT.with_max_search_transitions(1_000_000_000));
    measure("core.static-construct-index.1k", samples, || {
        Ok(composer
            .compose(black_box(&static_constructs), &core_style)?
            .lines()
            .len())
    })?;
    Ok(())
}

fn sample_count() -> usize {
    #[expect(
        clippy::disallowed_methods,
        reason = "The benchmark runner reads its requested sample count before timing operations."
    )]
    let samples = env::var("JLREQ_BENCH_SAMPLES");
    let parsed = match samples {
        Ok(raw) => match raw.parse::<usize>() {
            Ok(parsed) => Some(parsed),
            Err(_) => None,
        },
        Err(_) => None,
    }
    .filter(|value| *value > 0)
    .unwrap_or(9);
    parsed | 1
}

fn measure(
    name: &str,
    samples: usize,
    mut operation: impl FnMut() -> Result<usize, BenchmarkError>,
) -> Result<Duration, BenchmarkError> {
    for _ in 0..2 {
        black_box(operation()?);
    }
    let mut elapsed = Vec::with_capacity(samples);
    for _ in 0..samples {
        #[expect(
            clippy::disallowed_methods,
            reason = "The benchmark measures elapsed time for each operation."
        )]
        let started = Instant::now();
        black_box(operation()?);
        elapsed.push(started.elapsed());
    }
    elapsed.sort_unstable();
    let median = *elapsed
        .get(elapsed.len() / 2)
        .ok_or(BenchmarkError::NoSamples)?;
    println!("{name:40} {:>12} ns", median.as_nanos());
    Ok(median)
}

fn cyclic_value(values: &[usize], index: usize) -> Result<usize, BenchmarkError> {
    let wrapped = index
        .checked_rem(values.len())
        .ok_or(BenchmarkError::EmptyCycle)?;
    values
        .get(wrapped)
        .copied()
        .ok_or(BenchmarkError::MissingCycleValue)
}

fn fixture_fonts() -> Result<FontLibrary, BenchmarkError> {
    let mut fonts = FontLibrary::new();
    fonts.register_face(
        Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF),
        FontFaceOptions::new("Noto Sans JP", FontStyle::NORMAL),
    )?;
    fonts.register_face(
        Arc::<[u8]>::from(rwml_fonts::noto_sans_arabic_subset()),
        FontFaceOptions::new("Vazirmatn", FontStyle::NORMAL),
    )?;
    fonts.register_face(
        Arc::<[u8]>::from(font_test_data::NOTO_COLOR_EMOJI_FLAGS),
        FontFaceOptions::new("Noto Color Emoji", FontStyle::NORMAL),
    )?;
    fonts.register_face(
        Arc::<[u8]>::from(font_test_data::TINOS_SUBSET),
        FontFaceOptions::new("Tinos", FontStyle::NORMAL),
    )?;
    Ok(fonts)
}

fn variable_fonts() -> Result<FontLibrary, BenchmarkError> {
    let mut fonts = FontLibrary::new();
    fonts.register_face(
        Arc::<[u8]>::from(font_test_data::VAZIRMATN_VAR),
        FontFaceOptions::new("Vazirmatn", FontStyle::NORMAL),
    )?;
    Ok(fonts)
}

fn character_ranges(text: &str) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
    let mut characters = text.char_indices();
    std::iter::from_fn(move || {
        let (start, _) = characters.next()?;
        Some(start..characters.offset())
    })
}

fn many_span_document(text: &str) -> Result<Document, BenchmarkError> {
    let mut builder = DocumentBuilder::new(text);
    for (ordinal, range) in character_ranges(text).enumerate().step_by(2) {
        let family = if ordinal.is_multiple_of(4) {
            "Noto Sans JP"
        } else {
            "Tinos"
        };
        builder.span(range, SpanStyle::plain().with_family(family))?;
    }
    Ok(builder.build()?)
}

fn variable_span_document(text: &str) -> Result<Document, BenchmarkError> {
    const SEGMENT_LEN: usize = "variable ".len();
    let weight = OpenTypeTag::try_new("wght")?;
    let light = FontVariation::try_new(weight, 350.0)?;
    let bold = FontVariation::try_new(weight, 725.0)?;
    let mut builder = DocumentBuilder::new(text);
    for (ordinal, start) in (0..text.len()).step_by(SEGMENT_LEN).enumerate() {
        let variation = if ordinal.is_multiple_of(2) {
            light
        } else {
            bold
        };
        builder.span(
            start
                ..start
                    .checked_add(SEGMENT_LEN)
                    .ok_or(BenchmarkError::CountOverflow)?,
            SpanStyle::plain().with_variation(variation),
        )?;
    }
    Ok(builder.build()?)
}

fn complex_document(repetitions: usize) -> Result<Document, BenchmarkError> {
    const SEGMENT: &str = "漢12強注式\t\n";
    let text = SEGMENT.repeat(repetitions);
    let mut builder = DocumentBuilder::new(&text);
    for (repetition, (base, _)) in text.match_indices(SEGMENT).enumerate() {
        let at = |delta| base.checked_add(delta).ok_or(BenchmarkError::CountOverflow);
        let size = if repetition.is_multiple_of(2) {
            30.0
        } else {
            22.0
        };
        let span = SpanStyle::plain().with_font_size(FontSize::try_new(size)?);
        builder.span(base..at(11)?, span)?;
        builder.group_ruby(base..at(3)?, "かん")?;
        builder.tate_chu_yoko(at(3)?..at(5)?)?;
        builder.emphasis_dots(at(5)?..at(8)?, '・')?;
        builder.warichu(at(8)?..at(11)?)?;
        builder.script(at(11)?..at(14)?, "2", ScriptPosition::Superscript)?;
    }
    Ok(builder.build()?)
}

fn core_paragraph(
    cluster_count: usize,
    with_constructs: bool,
) -> Result<Paragraph, BenchmarkError> {
    let source = "日".repeat(cluster_count);
    let ranges: Vec<_> = character_ranges(&source).collect();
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
