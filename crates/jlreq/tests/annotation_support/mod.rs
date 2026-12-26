// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Native SDK annotation cases shared by corpus replay and the facade fuzzer.
//!
//! The normal domain is a fixed RTL prefix followed by printable standard lower-hex formatting of at most four original bytes.
//! Arbitrary controls and newlines remain in the generic fuzz branch and native separator regressions.

use std::ops::Range;
use std::sync::Arc;

use jlreq::{
    BaseDirection, Document, DocumentBuilder, FontLibrary, FontSize, InlineConstruct, LayoutEngine,
    LayoutError, LayoutOptions, LineExtent, Resource, ResourceLimits, ScriptPosition, SpanStyle,
    TextLayout, WritingMode,
};

const TEXT: &str = "\u{05d0}\u{05d1}\u{05d2}\u{05d3}X";
const OUTER: &str = "\u{05d0}\u{05d1}\u{05d2}\u{05d3}";
const INNER_PREFIX: &str = "\u{05d0}\u{05d1}";
const INNER_END: &str = "\u{05d0}\u{05d1}\u{05d2}";
const READING_PREFIX: &str = "\u{05d0}\u{05d1} AB ";
const EMPHASIS_MARK: char = '・';
const MAX_VARIATION_BYTES: usize = 4;
const LINE_EXTENT: f32 = 256.0;
const FONT_SIZE: f32 = 16.0;
const INNER_FONT_SIZE: f32 = 24.0;
const MAX_INPUT_BYTES: usize = 128;
const MAX_FONTS: usize = 1;
const MAX_FONT_BYTES: usize = 2 * 1024 * 1024;
const MAX_PARAGRAPHS: usize = 1;
const MAX_RUNS: usize = 32;
const MAX_GLYPHS: usize = 256;
const MAX_CONSTRUCTS: usize = 2;
const MAX_CORE_OPERATIONS: usize = 50_000;
const NO_CONSTRUCTS: usize = 0;
const SINGLE_CONSTRUCT: usize = 1;
const OVERLAPPING_CONSTRUCTS: usize = 2;
const INVALID_UTF8_OFFSET: usize = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Ruby,
    Emphasis,
    Script,
    Reference,
}

struct AnnotationCase<'a> {
    document: &'a Document,
    fonts: &'a FontLibrary,
    options: &'a LayoutOptions,
    expected: &'a TextLayout,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ExerciseReport {
    pub(crate) normal_cases: usize,
    pub(crate) annotation_owners: usize,
    pub(crate) builder_refusals: usize,
    pub(crate) resource_refusals: usize,
}

pub(crate) const EXPECTED: ExerciseReport = ExerciseReport {
    normal_cases: 8,
    annotation_owners: 14,
    builder_refusals: 4,
    resource_refusals: 8,
};

#[derive(Debug)]
pub(crate) enum ExerciseError {
    Layout(LayoutError),
    Geometry(jlreq::verify::Report),
    Missing(&'static str),
    Mismatch(&'static str),
}

impl std::fmt::Display for ExerciseError {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Layout(error) => error.fmt(output),
            Self::Geometry(report) => report.fmt(output),
            Self::Missing(value) => write!(output, "missing annotation fixture value: {value}"),
            Self::Mismatch(claim) => output.write_str(claim),
        }
    }
}

impl From<LayoutError> for ExerciseError {
    fn from(error: LayoutError) -> Self {
        Self::Layout(error)
    }
}

fn options(mode: WritingMode) -> Result<LayoutOptions, LayoutError> {
    let line_extent = LineExtent::try_new(LINE_EXTENT)?;
    Ok(
        LayoutOptions::new(line_extent, FontSize::try_new(FONT_SIZE)?)
            .with_base_direction(BaseDirection::RightToLeft)
            .with_writing_mode(mode)
            .with_limits(
                ResourceLimits::default()
                    .with_max_input_bytes(MAX_INPUT_BYTES)
                    .with_max_fonts(MAX_FONTS)
                    .with_max_font_bytes(MAX_FONT_BYTES)
                    .with_max_paragraphs(MAX_PARAGRAPHS)
                    .with_max_runs(MAX_RUNS)
                    .with_max_glyphs(MAX_GLYPHS)
                    .with_max_constructs(MAX_CONSTRUCTS)
                    .with_max_core_operations(MAX_CORE_OPERATIONS),
            ),
    )
}

fn document(kind: Kind, reading: &str) -> Result<Document, ExerciseError> {
    let outer = 0..OUTER.len();
    let inner = INNER_PREFIX.len()..INNER_END.len();
    let mut builder = DocumentBuilder::new(TEXT);
    builder.span(
        inner.clone(),
        SpanStyle::plain().with_font_size(FontSize::try_new(INNER_FONT_SIZE)?),
    )?;
    match kind {
        Kind::Ruby => {
            builder.group_ruby(outer, reading)?;
        },
        Kind::Emphasis => {
            builder.emphasis_dots(outer, EMPHASIS_MARK)?;
        },
        Kind::Script => {
            builder.script(outer, reading, ScriptPosition::Superscript)?;
        },
        Kind::Reference => {
            builder.reference_mark(outer, reading)?;
        },
    }
    let expected = if kind == Kind::Emphasis {
        SINGLE_CONSTRUCT
    } else {
        builder.emphasis_dots(inner, EMPHASIS_MARK)?;
        OVERLAPPING_CONSTRUCTS
    };
    let document = builder.build()?;
    if document.constructs().count() != expected {
        return Err(ExerciseError::Mismatch(
            "a required SDK construct was omitted",
        ));
    }
    Ok(document)
}

fn check_ownership(layout: &TextLayout, document: &Document) -> Result<(), ExerciseError> {
    if layout.source() != document.text() {
        return Err(ExerciseError::Mismatch(
            "annotation layout changed the source",
        ));
    }
    for glyph in layout.glyphs() {
        let base = glyph.source_range();
        if document.text().get(base.clone()).is_none_or(str::is_empty) {
            return Err(ExerciseError::Mismatch("glyph base is not nonempty UTF-8"));
        }
        if let Some(attribution) = glyph.annotation() {
            let construct = document
                .constructs()
                .nth(attribution.construct())
                .ok_or(ExerciseError::Missing("glyph annotation owner"))?;
            let outer = construct.range();
            if base.start < outer.start || outer.end < base.end {
                return Err(ExerciseError::Mismatch(
                    "annotation escaped its actual base",
                ));
            }
            let range = attribution.range();
            let owned = match construct {
                InlineConstruct::Ruby { annotation, .. }
                | InlineConstruct::Script { annotation, .. } => {
                    annotation.get(range).is_some_and(|piece| !piece.is_empty())
                },
                InlineConstruct::ReferenceMark { mark, .. } => {
                    mark.get(range).is_some_and(|piece| !piece.is_empty())
                },
                InlineConstruct::EmphasisDots { mark, .. } => range == (0..mark.len_utf8()),
                InlineConstruct::TateChuYoko { .. }
                | InlineConstruct::Warichu { .. }
                | InlineConstruct::Furiwake { .. }
                | InlineConstruct::Jidori { .. }
                | InlineConstruct::Formula { .. } => {
                    return Err(ExerciseError::Mismatch("unexpected annotation construct"));
                },
                _ => {
                    return Err(ExerciseError::Mismatch(
                        "unsupported future annotation construct",
                    ));
                },
            };
            if !owned || glyph.construct() != Some(attribution.construct()) {
                return Err(ExerciseError::Mismatch(
                    "annotation has invalid UTF-8 ownership",
                ));
            }
        }
    }
    for (ordinal, _) in document.constructs().enumerate() {
        if !layout.glyphs().any(|glyph| {
            glyph
                .annotation()
                .is_some_and(|annotation| annotation.construct() == ordinal)
        }) {
            return Err(ExerciseError::Mismatch(
                "an SDK construct produced no annotation glyphs",
            ));
        }
    }
    Ok(())
}

fn check_layout(layout: &TextLayout, document: &Document) -> Result<(), ExerciseError> {
    let report = jlreq::verify::inspect(layout);
    if !report.is_sound() {
        return Err(ExerciseError::Geometry(report));
    }
    check_ownership(layout, document)
}

fn check_replay(engine: &mut LayoutEngine, case: &AnnotationCase<'_>) -> Result<(), ExerciseError> {
    let written = jlreq::replay::write(case.document, case.options, case.fonts);
    let bundle = jlreq::replay::read(&written)?;
    if bundle.document() != case.document || bundle.options() != case.options {
        return Err(ExerciseError::Mismatch(
            "replay changed the document or options",
        ));
    }
    if !bundle.mismatched_faces(case.fonts).is_empty() {
        return Err(ExerciseError::Mismatch("replay changed the font identity"));
    }
    let replayed =
        engine.layout_document(bundle.document(), case.fonts, bundle.options().clone())?;
    check_layout(&replayed, bundle.document())?;
    if &replayed != case.expected {
        return Err(ExerciseError::Mismatch(
            "replayed annotation layout changed",
        ));
    }
    Ok(())
}

fn check_resource_refusal(
    engine: &mut LayoutEngine,
    case: &AnnotationCase<'_>,
) -> Result<(), ExerciseError> {
    let restricted = case
        .options
        .clone()
        .with_limits(ResourceLimits::default().with_max_constructs(NO_CONSTRUCTS));
    match engine.layout_document(case.document, case.fonts, restricted) {
        Err(LayoutError::ResourceLimit {
            resource: Resource::Constructs,
            limit,
            observed,
        }) if limit == NO_CONSTRUCTS && observed == case.document.constructs().count() => {},
        Err(error) => return Err(ExerciseError::Layout(error)),
        Ok(_) => return Err(ExerciseError::Mismatch("construct limit was not refused")),
    }
    let restored = engine.layout_document(case.document, case.fonts, case.options.clone())?;
    check_layout(&restored, case.document)?;
    if &restored != case.expected {
        return Err(ExerciseError::Mismatch(
            "resource refusal changed engine reuse",
        ));
    }
    Ok(())
}

fn check_invalid<T>(
    answer: Result<T, LayoutError>,
    expected_code: &'static str,
    expected_range: Range<usize>,
) -> Result<(), ExerciseError> {
    match answer {
        Err(LayoutError::InvalidDocument { code, range, .. })
            if code == expected_code && range == Some(expected_range) =>
        {
            Ok(())
        },
        Err(error) => Err(ExerciseError::Layout(error)),
        Ok(_) => Err(ExerciseError::Mismatch(
            "invalid annotation declaration was accepted",
        )),
    }
}

fn check_builder_refusals() -> Result<usize, ExerciseError> {
    let mut builder = DocumentBuilder::new(TEXT);
    let invalid = INVALID_UTF8_OFFSET..OUTER.len();
    let base = 0..OUTER.len();
    let refusals = [
        check_invalid(
            builder.group_ruby(invalid.clone(), READING_PREFIX),
            "document.invalid-construct-range",
            invalid,
        )?,
        check_invalid(
            builder.group_ruby(base.clone(), ""),
            "document.empty-ruby-annotation",
            base.clone(),
        )?,
        check_invalid(
            builder.script(base.clone(), "", ScriptPosition::Superscript),
            "document.empty-script-annotation",
            base.clone(),
        )?,
        check_invalid(
            builder.reference_mark(base.clone(), ""),
            "document.empty-reference-mark",
            base,
        )?,
    ];
    if builder.build()?.constructs().next().is_some() {
        return Err(ExerciseError::Mismatch(
            "refused builders mutated the document",
        ));
    }
    Ok(refusals.len())
}

pub(crate) fn exercise(data: &[u8]) -> Result<ExerciseReport, ExerciseError> {
    let variation: Vec<_> = data.iter().take(MAX_VARIATION_BYTES).copied().collect();
    let reading = format!("{READING_PREFIX}{variation:02x?}");
    let mut fonts = FontLibrary::new();
    fonts.register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))?;
    let mut engine = LayoutEngine::new();
    let mut cases = Vec::new();
    for kind in [Kind::Ruby, Kind::Emphasis, Kind::Script, Kind::Reference] {
        match kind {
            Kind::Ruby | Kind::Emphasis | Kind::Script | Kind::Reference => {},
        }
        let document = document(kind, &reading)?;
        for mode in WritingMode::ALL {
            let options = options(mode)?;
            let reused = engine.layout_document(&document, &fonts, options.clone())?;
            check_layout(&reused, &document)?;
            let fresh = LayoutEngine::new().layout_document(&document, &fonts, options.clone())?;
            check_layout(&fresh, &document)?;
            if reused != fresh {
                return Err(ExerciseError::Mismatch(
                    "fresh and reused annotation engines differ",
                ));
            }
            let case = AnnotationCase {
                document: &document,
                fonts: &fonts,
                options: &options,
                expected: &reused,
            };
            check_replay(&mut engine, &case)?;
            check_resource_refusal(&mut engine, &case)?;
            cases.push(document.constructs().count());
        }
    }
    let builder_refusals = check_builder_refusals()?;
    Ok(ExerciseReport {
        normal_cases: cases.len(),
        annotation_owners: cases.iter().sum(),
        builder_refusals,
        resource_refusals: cases.len(),
    })
}
