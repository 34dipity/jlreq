// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a layout costs, counted in work rather than in wall clock.
//!
//! `examples/benchmark.rs` measures medians, and a median is the wrong thing to gate on:
//! it moves with the machine, with the scheduler and with whatever else was running, so a CI job that compared one would either fail constantly or be tuned until it never fails.
//! Neither notices the regression that matters — the change that makes the search weigh ten times as many arrangements, or shape every grapheme against every face, while the wall clock on a fast laptop stays inside the noise.
//!
//! The decision trace already records that work, exactly and deterministically.
//! Every break pair the search weighed is an event; every shaping run is an event; every boundary Table 1 answered is an event.
//! Counting them per kind gives a number that is a function of the input and the code and of nothing else — the same on every machine, on every run,
//! in debug and in release.
//!
//! So this is the benchmark that can be a gate.
//! It is a golden, held byte for byte like the trace goldens beside it, and a change to any figure is a change a commit message has to explain.
//!
//! To adopt an intended change, run with `JLREQ_BLESS=1` and read the diff before committing it.
//! A count that moved without a reason is the finding, not the noise.

mod boundary_support;
mod equality_support;
mod golden_support;
mod options_support;

use boundary_support::FixtureError;
use equality_support::ensure_eq;
use options_support::layout_options;

use core::fmt::Write as _;
use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jlreq::trace::{Categories, DocumentTrace};
use jlreq::{
    Alignment, BaseDirection, Document, DocumentBuilder, FontLibrary, FontStyle, LayoutEngine,
    LayoutOptions, RubyKind, ScriptPosition, SpanStyle, TabAlignment, TabStop, WritingMode,
};

/// The environment variable that rewrites the golden instead of comparing it.
use golden_support::BLESS;

/// Where the counts live.
/// Where the counts live.
/// Beside the test rather than under `tests/goldens/`, which is the trace goldens' own directory and rejects a file belonging to no scenario of theirs.
const GOLDEN: &str = "tests/workload.txt";

fn fonts() -> Result<FontLibrary, jlreq::LayoutError> {
    let mut fonts = FontLibrary::new();
    fonts.register_face(
        Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF),
        jlreq::FontFaceOptions::new("Noto Sans JP", FontStyle::NORMAL).with_index(0),
    )?;
    fonts.register_face(
        Arc::<[u8]>::from(rwml_fonts::noto_sans_arabic_subset()),
        jlreq::FontFaceOptions::new("Vazirmatn", FontStyle::NORMAL).with_index(0),
    )?;
    fonts.register_face(
        Arc::<[u8]>::from(font_test_data::TINOS_SUBSET),
        jlreq::FontFaceOptions::new("Tinos", FontStyle::NORMAL).with_index(0),
    )?;
    Ok(fonts)
}

/// One measured shape: a name, a document, and the options it is laid out under.
struct Workload {
    name: &'static str,
    document: Document,
    options: LayoutOptions,
}

/// Ordinary Japanese prose at a book measure, which is the shape everything else is a deviation from.
fn prose() -> Result<Workload, jlreq::LayoutError> {
    let text = "日本語組版では、行長と約物の間隔を整える。".repeat(16);
    Ok(Workload {
        name: "prose.japanese",
        document: DocumentBuilder::new(text).build()?,
        options: layout_options(320.0, 16.0)?.with_alignment(Alignment::Justify),
    })
}

/// Mixed direction and three faces, which is what makes font selection cost anything.
fn mixed() -> Result<Workload, jlreq::LayoutError> {
    let text = "日本語 abc \u{645}\u{631}\u{62d}\u{628}\u{627} ".repeat(12);
    Ok(Workload {
        name: "prose.mixed-direction",
        document: DocumentBuilder::new(text).build()?,
        options: layout_options(320.0, 16.0)?.with_base_direction(BaseDirection::Auto),
    })
}

/// Every typed construct at once, in vertical composition.
fn constructs() -> Result<Workload, jlreq::LayoutError> {
    let text = "東京都割注の中身振分け段\n圏点圏点合印上付き下付き字取り12\t数式の後";
    let mut builder = DocumentBuilder::new(text);
    builder.mandatory_break(36)?;
    builder.ruby(
        0..9,
        "とうきょうと",
        jlreq::RubyOptions::new(RubyKind::Group),
    )?;
    builder.warichu(9..24)?;
    builder.furiwake(24..36, 3, 1.5)?;
    builder.emphasis_dots(37..49, '﹅')?;
    builder.reference_mark(49..55, "※")?;
    builder.script(55..64, "ちゅう", ScriptPosition::Superscript)?;
    builder.script(64..73, "した", ScriptPosition::Subscript)?;
    builder.jidori(73..82, 4)?;
    builder.tate_chu_yoko(82..84)?;
    builder.formula(85..91)?;
    Ok(Workload {
        name: "constructs.vertical",
        document: builder.build()?,
        options: layout_options(240.0, 16.0)?
            .with_writing_mode(WritingMode::VerticalRl)
            .with_tab_stops([TabStop::try_new(80.0, TabAlignment::Character('。'))?]),
    })
}

/// One span per character, which is the shape that makes itemization cost anything.
fn spans() -> Result<Workload, jlreq::LayoutError> {
    let text = "日本語ABC".repeat(24);
    let mut builder = DocumentBuilder::new(text.clone());
    let mut alternate = false;
    let mut positions = text.char_indices().peekable();
    while let Some((at, _)) = positions.next() {
        let end = positions.peek().map_or(text.len(), |(offset, _)| *offset);
        let style = if alternate {
            SpanStyle::plain().with_family("Tinos")
        } else {
            SpanStyle::plain().with_family("Noto Sans JP")
        };
        builder.span(at..end, style)?;
        alternate = !alternate;
    }
    Ok(Workload {
        name: "spans.one-per-character",
        document: builder.build()?,
        options: layout_options(320.0, 16.0)?,
    })
}

/// A measure narrow enough that every line is adjusted, which is the ladder's own cost.
fn tight() -> Result<Workload, jlreq::LayoutError> {
    let text = "日本語組版では、約物の間隔を整える。".repeat(12);
    Ok(Workload {
        name: "prose.tight-measure",
        document: DocumentBuilder::new(text).build()?,
        options: layout_options(84.0, 16.0)?.with_alignment(Alignment::Justify),
    })
}

fn workloads() -> Result<Vec<Workload>, jlreq::LayoutError> {
    Ok(vec![prose()?, mixed()?, constructs()?, spans()?, tight()?])
}

impl From<std::fmt::Error> for FixtureError {
    fn from(error: std::fmt::Error) -> Self {
        Self::Mismatch(error.to_string())
    }
}

/// What one workload costs, as lines a reader can diff.
fn render(workload: &Workload, fonts: &FontLibrary) -> Result<String, FixtureError> {
    let mut trace =
        DocumentTrace::with_categories(Categories::ALL, jlreq::core::trace::Categories::ALL);
    let mut engine = LayoutEngine::new();
    let layout = engine.layout_document_traced(
        &workload.document,
        jlreq::LayoutContext::new(fonts, workload.options.clone()),
        &mut trace,
    )?;

    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    for event in trace.events() {
        let slot = counts.entry(event.kind()).or_default();
        *slot = slot
            .checked_add(1)
            .ok_or_else(|| FixtureError::Mismatch("event count exceeds usize".into()))?;
    }

    let mut out = String::new();
    writeln!(out, "# {}", workload.name)?;
    writeln!(out, "bytes {}", workload.document.text().len())?;
    writeln!(out, "lines {}", layout.lines().len())?;
    writeln!(out, "glyphs {}", layout.glyphs().count())?;
    writeln!(out, "fonts {}", layout.fonts().len())?;
    writeln!(out, "diagnostics {}", layout.diagnostics().len())?;
    writeln!(
        out,
        "events {}{}",
        trace.events().len(),
        if trace.is_truncated() {
            " (truncated)"
        } else {
            ""
        }
    )?;
    for (kind, count) in counts {
        writeln!(out, "  {kind} {count}")?;
    }
    Ok(out)
}

fn golden_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN)
}

/// The work every documented shape costs, held to the figure it cost last time.
#[test]
fn the_work_one_layout_costs_is_the_work_it_cost_before() -> Result<(), Box<dyn Error>> {
    let fonts = fonts()?;
    let mut rendered = String::new();
    for workload in workloads()? {
        rendered.push_str(&render(&workload, &fonts)?);
        rendered.push('\n');
    }

    let path = golden_path();
    if golden_support::blessing() {
        golden_support::directory(path.parent().unwrap_or_else(|| Path::new(".")))?;
        golden_support::record(&path, rendered.as_bytes())?;
        return Ok(());
    }
    let stored = fs::read_to_string(&path).map_err(|error| {
        format!("{GOLDEN} is unreadable ({error}); run the suite with {BLESS}=1 to write it")
    })?;
    ensure_eq!(
        stored,
        rendered,
        "the work a layout costs moved. Every figure here is a function of the input and \
         the code alone, so one that changed is a change in what the library does -- read \
         the diff, state why in the commit message, and run with {BLESS}=1 to adopt it."
    );
    Ok(())
}

/// The counts are a function of the input and the code, and of nothing else.
///
/// A figure that moved between two runs of one binary would make the golden above a flake rather than a gate, and a flaky gate is turned off within a month.
#[test]
fn the_same_input_costs_the_same_twice() -> Result<(), Box<dyn Error>> {
    let fonts = fonts()?;
    for workload in workloads()? {
        let first = render(&workload, &fonts)?;
        let second = render(&workload, &fonts)?;
        ensure_eq!(first, second, "{} is not deterministic", workload.name);
    }
    Ok(())
}
