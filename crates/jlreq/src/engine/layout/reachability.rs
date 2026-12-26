// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Every code this crate publishes is produced by some input.
//!
//! The façade checks its errors and diagnostics alongside `crates/jlreq-core/tests/error_reachability.rs`.
//!
//! `just repository` holds `docs/error-codes.md` and the string literals to each other in both directions, which catches a code that is documented and absent or present and undocumented.
//! It cannot catch a code that is both and that no input reaches — a promise to handle a case that cannot happen, and a guard that can be weakened into a no-op without a single gate noticing.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate as jlreq;

use jlreq::{
    Diagnostic, DocumentBuilder, FontLibrary, FontStyle, LayoutError, LayoutOptions, MetricsFrame,
    ResourceLimits, RubyKind, RubyRun, SpanStyle, Style,
};

/// The namespaces this crate owns.
const OWNED: [&str; 7] = [
    "document", "font", "limit", "layout", "shaping", "bidi", "option",
];

#[derive(Debug)]
enum WitnessError {
    Io(std::io::Error),
    Layout(LayoutError),
    Violation(String),
}

impl From<std::io::Error> for WitnessError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<LayoutError> for WitnessError {
    fn from(error: LayoutError) -> Self {
        Self::Layout(error)
    }
}

impl From<String> for WitnessError {
    fn from(error: String) -> Self {
        Self::Violation(error)
    }
}

impl From<&str> for WitnessError {
    fn from(error: &str) -> Self {
        Self::Violation(error.to_owned())
    }
}

impl fmt::Display for WitnessError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(formatter),
            Self::Layout(error) => error.fmt(formatter),
            Self::Violation(message) => formatter.write_str(message),
        }
    }
}

impl Error for WitnessError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Layout(error) => Some(error),
            Self::Violation(_) => None,
        }
    }
}

/// Codes no test can reach, each with the reason and what would change it.
///
/// The list is deliberately tiny and every entry names a condition outside a test process rather than an input nobody bothered to write.
/// An entry added for any other reason is the gate being narrowed instead of the code being witnessed.
const UNWITNESSED: [(&str, &str); 1] = [(
    "font.system-family-not-found",
    "reached only through the opt-in `system-fonts` feature, which queries the machine's \
     own installed faces and therefore answers differently on every machine",
)];

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_default()
}

/// Whether the repository's own error-code reference is reachable from here.
///
/// It is not when this crate is a published `.crate` archive: `scripts/verify-crates.sh` extracts each package and runs its whole suite, and `docs/error-codes.md` lives at the workspace root, outside every package.
/// The subject of this test is that document, so where the document is absent there is nothing to check.
///
/// That is not a silence anything can hide behind.
/// `xtask repository` fails if the document and the product's own string literals name different sets, and it runs in the repository where the document always exists — so in the only place this check can be lost, a different gate has already failed.
fn reference_is_present() -> Result<bool, WitnessError> {
    reference_metadata(fs::metadata(workspace_root().join("docs/error-codes.md")))
}

fn reference_metadata(metadata: std::io::Result<fs::Metadata>) -> Result<bool, WitnessError> {
    match metadata {
        Ok(metadata) => Ok(metadata.is_file()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(WitnessError::Io(error)),
    }
}

#[test]
fn reference_lookup_refuses_every_injected_non_missing_io_fault() -> Result<(), WitnessError> {
    for kind in [
        std::io::ErrorKind::PermissionDenied,
        std::io::ErrorKind::Interrupted,
        std::io::ErrorKind::Other,
    ] {
        let refused = reference_metadata(Err(std::io::Error::from(kind)));
        match refused {
            Err(WitnessError::Io(error)) if error.kind() == kind => {},
            unexpected => {
                return Err(WitnessError::Violation(format!(
                    "reference lookup erased {kind:?}: {unexpected:?}"
                )));
            },
        }
    }
    match reference_metadata(Err(std::io::Error::from(std::io::ErrorKind::NotFound))) {
        Ok(false) => Ok(()),
        unexpected => Err(WitnessError::Violation(format!(
            "an absent packaged reference was not distinguished: {unexpected:?}"
        ))),
    }
}

fn documented() -> Result<BTreeSet<String>, WitnessError> {
    let table = fs::read_to_string(workspace_root().join("docs/error-codes.md"))?;
    Ok(table
        .lines()
        .filter_map(|line| line.strip_prefix("| `"))
        .filter_map(|rest| rest.split_once('`'))
        .map(|(code, _)| code.to_owned())
        .filter(|code| {
            code.split_once('.')
                .is_some_and(|(namespace, _)| OWNED.contains(&namespace))
        })
        .filter(|code| {
            !matches!(
                code.as_str(),
                "layout.overfull" | "layout.widow" | "layout.frame-contradicts-advance"
            )
        })
        .collect())
}

fn fixture() -> Result<FontLibrary, LayoutError> {
    let mut fonts = FontLibrary::new();
    fonts.register_face(
        Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF),
        crate::FontFaceOptions::new("Noto Sans JP", FontStyle::NORMAL).with_index(0),
    )?;
    Ok(fonts)
}

#[cfg(test)]
fn options() -> Result<LayoutOptions, LayoutError> {
    crate::lengths::layout_options(8_000.0, 32.0)
}

/// A range clippy will not read as a literal, because the point of these is that they are empty or reversed and a literal one is a lint rather than a fixture.
/// A page whose cells hold one character at the font size of [`options`].
fn page_format(
    characters: i32,
    lines: i32,
    columns: i32,
) -> Result<jlreq::PageFormat, LayoutError> {
    let counts = jlreq::GridCounts {
        characters_per_line: characters,
        lines_per_column: lines,
        columns,
    };
    jlreq::PageFormat::try_new(options()?.font_size(), counts)
}

fn malformed(start: usize, end: usize) -> std::ops::Range<usize> {
    std::ops::Range { start, end }
}

/// The code one attempt produced, or `None` where it succeeded.
fn code_of<T>(result: Result<T, LayoutError>) -> Option<String> {
    match result {
        Ok(_) => None,
        Err(error) => Some(error.code().to_owned()),
    }
}

/// One witness per code, each the smallest input that reaches it.
/// One code, and what the input meant to reach it actually produced.
type Attempt = (&'static str, Option<String>);

const BASE_SOURCE: &str = "日本語組版";
const FIRST_BASE_END: usize = "日".len();
const SECOND_BASE_END: usize = "日本".len();
const THIRD_BASE_END: usize = "日本語".len();
const FOURTH_BASE_END: usize = "日本語組".len();
const READING: &str = "るび";
const FIRST_READING_END: usize = "る".len();
const UTF8_CONTINUATION_OFFSET: usize = 1;
const UNPREPARED_EMPHASIS_UNITS: i32 = 1;
const CROSS_PARAGRAPH_END: usize = "日本\n語".len();
const GRAPHEME_BASE_END: usize = "か".len();
const INVALID_LINE_EXTENT_UNITS: i32 = -64;

#[cfg(test)]
fn witnesses() -> Result<Vec<Attempt>, WitnessError> {
    let fonts = fixture()?;
    let mut found: Vec<Attempt> = Vec::new();
    buffer_witnesses(&mut found)?;
    range_witnesses(&mut found)?;
    construct_parameter_witnesses(&mut found);
    ruby_run_witnesses(&mut found)?;
    paragraph_witnesses(&mut found, &fonts)?;
    anchor_witnesses(&mut found, &fonts)?;
    block_witnesses(&mut found)?;
    page_witnesses(&mut found, &fonts)?;
    font_witnesses(&mut found)?;
    option_witnesses(&mut found, &fonts)?;
    resource_witnesses(&mut found, &fonts)?;
    Ok(found)
}

fn anchor_witnesses(found: &mut Vec<Attempt>, fonts: &FontLibrary) -> Result<(), WitnessError> {
    let em = options()?.font_size();
    let item = jlreq::Illustration::from_dimensions(em.0, em.0)?;
    let mut picture = DocumentBuilder::new(BASE_SOURCE);
    picture.illustration("image", jlreq::Anchor::new("p", 0), item)?;
    found.push(("document.invalid-anchor", code_of(picture.clone().build())));
    picture.paragraph("p", 0..BASE_SOURCE.len())?;
    found.push((
        "document.requires-pages",
        code_of(jlreq::layout_document(&picture.build()?, fonts, options()?)),
    ));
    let mut book = DocumentBuilder::new("日\n本");
    book.parallel_note("note", 0..FIRST_BASE_END, jlreq::Anchor::new("p", 0))?
        .paragraph("p", "日\n".len().."日\n本".len())?;
    let page = page_format(2, 2, 1)?;
    found.push((
        "document.missing-parallel-area",
        code_of(jlreq::layout_document(
            &book.build()?,
            fonts,
            LayoutOptions::for_pages(page),
        )),
    ));
    Ok(())
}

fn block_witnesses(found: &mut Vec<Attempt>) -> Result<(), WitnessError> {
    let mut builder = DocumentBuilder::new(BASE_SOURCE);
    found.push((
        "document.invalid-block-id",
        code_of(builder.paragraph("", 0..BASE_SOURCE.len())),
    ));
    builder.paragraph("partial", 0..FIRST_BASE_END)?;
    found.push(("document.invalid-block-range", code_of(builder.build())));
    let mut twice = DocumentBuilder::new(BASE_SOURCE);
    twice
        .paragraph("body", 0..BASE_SOURCE.len())?
        .paragraph("body", 0..BASE_SOURCE.len())?;
    found.push(("document.duplicate-block-id", code_of(twice.build())));
    Ok(())
}

fn page_witnesses(found: &mut Vec<Attempt>, fonts: &FontLibrary) -> Result<(), WitnessError> {
    let mut layout = jlreq::layout("日", fonts, options()?)?;
    let mut line = layout.lines.pop().ok_or("missing source line")?;
    let glyph = line.glyphs.first_mut().ok_or("missing source character")?;
    glyph.x = i32::MAX;
    let page = page_format(1, 1, 2)?;
    let position = page
        .grid
        .position(jlreq_core::WritingMode::HorizontalTb, 1, 0)
        .ok_or("missing column")?;
    found.push((
        "document.page-coordinate-overflow",
        code_of(line.on_page(position)),
    ));
    found.push((
        "document.incomplete-page",
        code_of(super::pair_placements(
            vec![line],
            Vec::<jlreq_core::PagePosition>::new(),
        )),
    ));
    let options = LayoutOptions::for_pages(page);
    found.push((
        "document.invalid-page-labels",
        code_of(jlreq::PageLabels::new(options.font_size()).omit_page_numbers_on(&[0])),
    ));
    let mut labeled = DocumentBuilder::new("日");
    labeled.page_labels(
        jlreq::PageLabels::new(options.font_size()).with_running_heads("日本語組版", None)?,
    );
    found.push((
        "layout.label-does-not-fit",
        code_of(jlreq::layout_document(
            &labeled.build()?,
            fonts,
            options.clone(),
        )),
    ));
    let mut book = DocumentBuilder::new("日");
    book.heading(
        "chapter",
        0..FIRST_BASE_END,
        crate::BlockHeading::new(2).map_err(|e| e.to_string())?,
    )?;
    found.push((
        "layout.line-does-not-fit",
        code_of(jlreq::layout_document(
            &book.build()?,
            fonts,
            options.clone(),
        )),
    ));
    let mut tabbed = DocumentBuilder::new("日");
    let cell = options.font_size;
    let mut table = jlreq::Table::from_dimensions(cell.inline_extent(), vec![cell.block_extent()])?;
    table.caption.push(cell.block_extent());
    tabbed
        .paragraph("p", 0..FIRST_BASE_END)?
        .table("table", jlreq::Anchor::new("p", 0), table)?;
    found.push((
        "layout.table-does-not-fit",
        code_of(jlreq::layout_document(&tabbed.build()?, fonts, options)),
    ));
    Ok(())
}

#[test]
fn the_frame_warning_survives_conversion_to_document_coordinates() {
    use jlreq_core::{Cluster, Composer, Frame, InlineExtent, Paragraph, ShapedText, Size};

    let text = ShapedText::new(
        "、",
        Size::square(1_000).unwrap(),
        Frame::FullEm,
        [Cluster::new(0..3, InlineExtent::from_units(400))],
    )
    .unwrap();
    let paragraph = Paragraph::builder(text, InlineExtent::from_units(4_000))
        .build()
        .unwrap();
    let layout = Composer::new()
        .compose(&paragraph, &Style::default())
        .unwrap();
    let original = layout.diagnostics().first().unwrap();
    let diagnostic = Diagnostic::from_core(original, Some(10..13));
    assert_eq!(diagnostic.code(), "layout.frame-contradicts-advance");
    assert_eq!(diagnostic.message(), original.message());
    assert_eq!(diagnostic.severity(), original.severity());
    assert_eq!(diagnostic.range(), Some(10..13));
    assert_eq!(diagnostic.jlreq(), Some("3.1.2"));
}

#[test]
fn an_oversized_table_explains_why_the_column_cannot_hold_it() {
    let options = LayoutOptions::for_pages(page_format(1, 1, 2).unwrap());
    let mut tabbed = DocumentBuilder::new("日");
    let cell = options.font_size;
    let mut table =
        jlreq::Table::from_dimensions(cell.inline_extent(), vec![cell.block_extent()]).unwrap();
    table.caption.push(cell.block_extent());
    tabbed
        .paragraph("p", 0..FIRST_BASE_END)
        .unwrap()
        .table("table", jlreq::Anchor::new("p", 0), table)
        .unwrap();
    let document = tabbed.build().unwrap();
    let error = jlreq::layout_document(&document, &fixture().unwrap(), options).unwrap_err();
    assert_eq!(error.code(), "layout.table-does-not-fit");
    assert_eq!(error.message(), Some("a table cannot fit its column"));
}

fn buffer_witnesses(found: &mut Vec<Attempt>) -> Result<(), WitnessError> {
    let mut buffer = super::Buffer::new();
    found.push((
        "shaping.buffer-reservation",
        code_of(super::reserved_buffer(&mut buffer, usize::MAX)),
    ));
    found.push((
        "bidi.invalid-state",
        code_of(
            crate::engine::bidi::ParagraphLevels::from_native(
                unicode_bidi::ParagraphBidiInfo::new("日", None),
            )
            .line(UTF8_CONTINUATION_OFFSET..FIRST_BASE_END)
            .map(|_| ()),
        ),
    ));
    let missing_emphasis = crate::engine::preparation::AttachmentShape {
        global_ordinal: 0,
        base: 0..FIRST_BASE_END,
        text: crate::engine::preparation::AttachmentText::Emphasis(BTreeMap::new()),
    };
    found.push((
        "shaping.emphasis-size",
        code_of(missing_emphasis.prepared_for(
            jlreq::core::Size::square(UNPREPARED_EMPHASIS_UNITS).map_err(LayoutError::from)?,
            &(0..FIRST_BASE_END),
        )),
    ));

    Ok(())
}

fn range_witnesses(found: &mut Vec<Attempt>) -> Result<(), WitnessError> {
    let mut builder = DocumentBuilder::new(BASE_SOURCE);
    found.push((
        "document.invalid-span-range",
        code_of(
            builder
                .span(
                    malformed(FIRST_BASE_END, FIRST_BASE_END),
                    SpanStyle::plain(),
                )
                .map(|_| ()),
        ),
    ));
    builder.span(0..FIRST_BASE_END, SpanStyle::plain())?;
    found.push((
        "document.overlapping-spans",
        code_of(
            builder
                .span(0..SECOND_BASE_END, SpanStyle::plain())
                .map(|_| ()),
        ),
    ));
    found.push((
        "document.invalid-paragraph-style-range",
        code_of(
            builder
                .paragraph_style(
                    malformed(THIRD_BASE_END, FIRST_BASE_END),
                    jlreq::ParagraphStyle::new(),
                )
                .map(|_| ()),
        ),
    ));
    builder.paragraph_style(0..SECOND_BASE_END, jlreq::ParagraphStyle::new())?;
    found.push((
        "document.overlapping-paragraph-styles",
        code_of(
            builder
                .paragraph_style(FIRST_BASE_END..THIRD_BASE_END, jlreq::ParagraphStyle::new())
                .map(|_| ()),
        ),
    ));
    found.push((
        "document.invalid-break",
        code_of(
            builder
                .mandatory_break(UTF8_CONTINUATION_OFFSET)
                .map(|_| ()),
        ),
    ));
    found.push((
        "document.invalid-construct-range",
        code_of(
            builder
                .emphasis_dots(malformed(FIRST_BASE_END, FIRST_BASE_END), '\u{fe45}')
                .map(|_| ()),
        ),
    ));
    Ok(())
}

fn construct_parameter_witnesses(found: &mut Vec<Attempt>) {
    let mut builder = DocumentBuilder::new(BASE_SOURCE);
    found.push((
        "document.empty-ruby-annotation",
        code_of(
            builder
                .ruby(
                    0..FIRST_BASE_END,
                    "",
                    crate::RubyOptions::new(RubyKind::Mono),
                )
                .map(|_| ()),
        ),
    ));
    found.push((
        "document.invalid-furiwake-columns",
        code_of(
            builder
                .furiwake(
                    0..SECOND_BASE_END,
                    0,
                    crate::units::Fixed26_6::ZERO.to_f32(),
                )
                .map(|_| ()),
        ),
    ));
    found.push((
        "document.invalid-jidori-cells",
        code_of(builder.jidori(0..SECOND_BASE_END, 0).map(|_| ())),
    ));
    found.push((
        "document.empty-reference-mark",
        code_of(builder.reference_mark(0..FIRST_BASE_END, "").map(|_| ())),
    ));
    found.push((
        "document.empty-script-annotation",
        code_of(
            builder
                .script(0..FIRST_BASE_END, "", jlreq::ScriptPosition::Superscript)
                .map(|_| ()),
        ),
    ));
}

fn ruby_run_witnesses(found: &mut Vec<Attempt>) -> Result<(), WitnessError> {
    found.push((
        "document.ruby-reading-count",
        code_of(DocumentBuilder::new(BASE_SOURCE).mono_ruby(0..SECOND_BASE_END, [READING])),
    ));

    let mut group = DocumentBuilder::new(BASE_SOURCE);
    group.ruby(
        SECOND_BASE_END..FOURTH_BASE_END,
        READING,
        crate::RubyOptions::new(RubyKind::Group).with_runs([
            RubyRun::new(SECOND_BASE_END..THIRD_BASE_END, 0..FIRST_READING_END),
            RubyRun::new(
                THIRD_BASE_END..FOURTH_BASE_END,
                FIRST_READING_END..READING.len(),
            ),
        ]),
    )?;
    found.push((
        "document.group-ruby-run-count",
        code_of(group.build().map(|_| ())),
    ));

    let mut stray = DocumentBuilder::new(BASE_SOURCE);
    stray.ruby(
        SECOND_BASE_END..FOURTH_BASE_END,
        READING,
        crate::RubyOptions::new(RubyKind::Mono).with_runs([RubyRun::new(
            THIRD_BASE_END..FOURTH_BASE_END,
            0..FIRST_READING_END,
        )]),
    )?;
    found.push((
        "document.invalid-ruby-run",
        code_of(stray.build().map(|_| ())),
    ));

    let mut partial = DocumentBuilder::new(BASE_SOURCE);
    partial.ruby(
        SECOND_BASE_END..FOURTH_BASE_END,
        READING,
        crate::RubyOptions::new(RubyKind::Mono).with_runs([RubyRun::new(
            SECOND_BASE_END..THIRD_BASE_END,
            0..FIRST_READING_END,
        )]),
    )?;
    found.push((
        "document.incomplete-ruby-runs",
        code_of(partial.build().map(|_| ())),
    ));

    let mut conflicting = DocumentBuilder::new("日本語");
    conflicting.mandatory_break(FIRST_BASE_END)?;
    conflicting.prohibit_break(FIRST_BASE_END)?;
    found.push((
        "document.conflicting-break",
        code_of(conflicting.build().map(|_| ())),
    ));

    Ok(())
}

fn paragraph_witnesses(found: &mut Vec<Attempt>, fonts: &FontLibrary) -> Result<(), WitnessError> {
    let mut crossing = DocumentBuilder::new("日本\n語組");
    crossing.emphasis_dots(0..CROSS_PARAGRAPH_END, '\u{fe45}')?;
    found.push((
        "document.construct-crosses-paragraph",
        code_of(jlreq::layout_document(&crossing.build()?, fonts, options()?).map(|_| ())),
    ));

    let mut split_paragraph = DocumentBuilder::new("日本\n語組");
    split_paragraph.paragraph_style(0..CROSS_PARAGRAPH_END, jlreq::ParagraphStyle::new())?;
    found.push((
        "document.paragraph-style-splits-paragraph",
        code_of(jlreq::layout_document(&split_paragraph.build()?, fonts, options()?).map(|_| ())),
    ));

    let mut mono = DocumentBuilder::new("日本語");
    mono.ruby(
        0..SECOND_BASE_END,
        "る",
        crate::RubyOptions::new(RubyKind::Mono),
    )?;
    found.push((
        "document.mono-ruby-cluster-count",
        code_of(jlreq::layout_document(&mono.build()?, fonts, options()?).map(|_| ())),
    ));

    let mut grapheme = DocumentBuilder::new("か\u{3099}き");
    grapheme.span(
        0..GRAPHEME_BASE_END,
        SpanStyle::plain().with_frame(MetricsFrame::HalfEm),
    )?;
    found.push((
        "document.span-splits-grapheme",
        code_of(jlreq::layout_document(&grapheme.build()?, fonts, options()?).map(|_| ())),
    ));

    Ok(())
}

fn font_witnesses(found: &mut Vec<Attempt>) -> Result<(), WitnessError> {
    found.push((
        "font.invalid",
        code_of(
            FontLibrary::new()
                .register_face(
                    Arc::<[u8]>::from(&b"not a font"[..]),
                    crate::FontFaceOptions::new("x", FontStyle::NORMAL).with_index(0),
                )
                .map(|_| ()),
        ),
    ));
    found.push((
        "font.none-registered",
        code_of(jlreq::layout("日本語", &FontLibrary::new(), options()?).map(|_| ())),
    ));

    let mut foreign = FontLibrary::new();
    let stranger = foreign.register_face(
        Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF),
        crate::FontFaceOptions::new("Noto Sans JP", FontStyle::NORMAL).with_index(0),
    )?;
    let mut borrowing = fixture()?;
    found.push((
        "font.unknown-id",
        code_of(borrowing.set_fallback_order([&stranger])),
    ));

    Ok(())
}

fn option_code<T>(result: Result<T, LayoutError>) -> Option<String> {
    let Err(error @ LayoutError::InvalidOption { .. }) = result else {
        return None;
    };
    Some(error.code().to_owned())
}

fn option_witnesses(found: &mut Vec<Attempt>, fonts: &FontLibrary) -> Result<(), WitnessError> {
    use self::option_code as reason;
    use crate::{
        FontVariation, GlyphScale, Illustration, LineExtent, PageFormat, Point, RegionPlan,
        RubyScale, TabAlignment, TabStop, Table,
    };
    let zero = crate::units::zero();
    let one = crate::units::to_f32(64);
    let far = crate::units::to_f32(i32::MAX);
    let unit = jlreq::FontSize::try_new(one)?;
    let bad = crate::units::to_f32(INVALID_LINE_EXTENT_UNITS);
    let page = page_format(2, 3, 1)?;
    let wide = jlreq::GridCounts {
        characters_per_line: 8_388_608,
        lines_per_column: 1,
        columns: 1,
    };
    let tag = jlreq::OpenTypeTag::try_new("wght")?;
    let mut base = DocumentBuilder::new("ab");
    let saved = jlreq::replay::write(&base.build()?, &options()?, fonts);
    let skew = saved.replace("skew=0", "skew=5760");
    let labels = jlreq::PageLabels::new(unit);
    let notes = jlreq::ParallelNoteArea::try_new(jlreq::ParallelNoteEdge::Right, unit, 2)?;
    let table = Table::try_new(one, &[one])?;
    let image = Illustration::try_new(one, one)?;
    let side = jlreq::IllustrationSide::InlineStart;
    let mut check = |code, actual| found.push((code, actual));
    check("option.line-extent", reason(LineExtent::try_new(bad)));
    check("option.font-size", reason(jlreq::FontSize::try_new(zero)));
    check("option.line-gap", reason(options()?.with_line_gap(bad)));
    check("option.column-gap", reason(page.with_column_gap(bad)));
    check(
        "option.page-format",
        reason(PageFormat::try_new(unit, wide)),
    );
    check("option.variation", reason(FontVariation::try_new(tag, far)));
    check("option.language", reason(options()?.with_language("")));
    check("option.tab-width", reason(options()?.with_tab_width(0)));
    check("option.tag", reason(jlreq::OpenTypeTag::try_new("bad")));
    check("option.point", reason(Point::try_new(far, one)));
    let indent = options()?.with_first_line_indent(bad);
    check("option.first-line-indent", reason(indent));
    check(
        "option.tab-stop",
        reason(TabStop::try_new(zero, TabAlignment::Start)),
    );
    check("option.ruby-scale", reason(RubyScale::try_new(zero, one)));
    check("option.glyph-scale", reason(GlyphScale::try_new(one, zero)));
    check("option.synthetic-skew", reason(jlreq::replay::read(&skew)));
    check("option.region-extent", reason(RegionPlan::builder(zero)));
    check("option.label-gap", reason(labels.with_gap(bad)));
    let gap = notes.with_note_gap(bad);
    check("option.parallel-note-gap", reason(gap));
    check(
        "option.parallel-clearance",
        reason(notes.with_clearance(bad)),
    );
    check(
        "option.furiwake-line-gap",
        reason(base.furiwake(0..2, 2, bad)),
    );
    check("option.table-inline", reason(Table::try_new(zero, &[one])));
    check("option.table-rows", reason(Table::try_new(one, &[])));
    let header = table.clone().with_header(&[zero]);
    check("option.table-header", reason(header));
    let caption = table.clone().with_caption(&[zero]);
    check("option.table-caption", reason(caption));
    check("option.table-gap", reason(table.with_gap(bad)));
    let inline = Illustration::try_new(zero, one);
    check("option.illustration-inline", reason(inline));
    let block = Illustration::try_new(one, zero);
    check("option.illustration-block", reason(block));
    let wrap = image.wrap_with(side, bad, 1);
    check("option.illustration-gap", reason(wrap));
    Ok(())
}

fn resource_witnesses(found: &mut Vec<Attempt>, fonts: &FontLibrary) -> Result<(), WitnessError> {
    for (code, limits) in [
        (
            "limit.input-bytes",
            ResourceLimits::default().with_max_input_bytes(0),
        ),
        ("limit.fonts", ResourceLimits::default().with_max_fonts(0)),
        (
            "limit.font-bytes",
            ResourceLimits::default().with_max_font_bytes(0),
        ),
        (
            "limit.paragraphs",
            ResourceLimits::default().with_max_paragraphs(0),
        ),
        ("limit.runs", ResourceLimits::default().with_max_runs(0)),
        ("limit.glyphs", ResourceLimits::default().with_max_glyphs(0)),
        (
            "limit.constructs",
            ResourceLimits::default().with_max_constructs(0),
        ),
        (
            "limit.core-operations",
            ResourceLimits::default().with_max_core_operations(0),
        ),
    ] {
        let mut document = DocumentBuilder::new(BASE_SOURCE);
        document.emphasis_dots(0..FIRST_BASE_END, '\u{fe45}')?;
        found.push((
            code,
            code_of(
                jlreq::layout_document(&document.build()?, fonts, options()?.with_limits(limits))
                    .map(|_| ()),
            ),
        ));
    }
    Ok(())
}

/// Every diagnostic a successful layout or flow reports, from the inputs that reach each code.
///
/// A measure narrower than one character, with nowhere to break, reaches `layout.overfull`; a glyph no registered face covers reaches `font.missing-glyph`; and a family nothing declares, asked for by a span rather than by the options, reaches `font.unknown-family`.
/// The block axis is reached by a page shorter than one line and by a plan that runs out of pages, on a measure one character wide so that nine characters are nine lines.
#[cfg(test)]
fn reported() -> Result<Vec<Diagnostic>, LayoutError> {
    let fonts = fixture()?;
    let mut found = Vec::new();
    let narrow = crate::lengths::layout_options(8.0, 32.0)?;
    found.extend_from_slice(jlreq::layout("日本語", &fonts, narrow)?.diagnostics());
    found.extend_from_slice(jlreq::layout("\u{10FFFD}", &fonts, options()?)?.diagnostics());
    let mut named = DocumentBuilder::new("日本語");
    named.span(0..9, SpanStyle::plain().with_family("No Such Family"))?;
    found.extend_from_slice(
        jlreq::layout_document(&named.build()?, &fonts, options()?)?.diagnostics(),
    );
    let tall = crate::lengths::layout_options(16.0, 16.0)?;
    let layout = jlreq::layout("日本語一二三四五六", &fonts, tall)?;
    for plan in [
        jlreq::RegionPlan::builder(1.0)?.build()?,
        jlreq::RegionPlan::builder(16.0)?.count(1).build()?,
    ] {
        found.extend_from_slice(layout.flow(&plan)?.diagnostics());
    }
    Ok(found)
}

/// The codes that arrive as diagnostics on a successful layout rather than as errors.
fn diagnosed() -> Result<BTreeSet<String>, LayoutError> {
    Ok(reported()?
        .iter()
        .map(|diagnostic| diagnostic.code().to_owned())
        .collect())
}

/// Every diagnostic row `docs/error-codes.md` publishes, as its code and its JLReq cell.
///
/// The column belongs to the diagnostics table alone, so a row of any other table, which has two cells rather than three, is not read.
fn published_rows(table: &str) -> Vec<(String, String)> {
    table
        .lines()
        .filter(|line| line.starts_with("| `"))
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            let [_, code, cell, _, _] = cells.as_slice() else {
                return None;
            };
            Some((code.trim_matches('`').to_owned(), (*cell).to_owned()))
        })
        .collect()
}

/// Every diagnostic a caller reads cites the address `docs/error-codes.md` publishes for its code.
///
/// The core holds each of its own codes to the section that states its rule (`crates/jlreq-core/tests/trace_addresses.rs`).
/// This holds the facade to the same table: an address it substituted for the core's, or dropped on the way, or gave a font code of its own, fails here.
#[test]
fn every_diagnostic_cites_the_address_the_reference_publishes() -> Result<(), WitnessError> {
    if !reference_is_present()? {
        return Ok(());
    }
    let mut published = BTreeMap::new();
    for (code, cell) in published_rows(&fs::read_to_string(
        workspace_root().join("docs/error-codes.md"),
    )?) {
        let address = match cell.as_str() {
            "none" => None,
            cited => Some(
                cited
                    .strip_prefix('§')
                    .ok_or_else(|| format!("`{code}` states `{cited}`, not `§x.y` or `none`"))?
                    .to_owned(),
            ),
        };
        published.insert(code, address);
    }
    let reported = reported()?;
    let wrong: Vec<String> = reported
        .iter()
        .filter(|diagnostic| {
            published.get(diagnostic.code()) != Some(&diagnostic.jlreq().map(str::to_owned))
        })
        .map(|diagnostic| {
            format!(
                "`{code}` cites {cited:?}, and docs/error-codes.md publishes {stated:?}",
                code = diagnostic.code(),
                cited = diagnostic.jlreq(),
                stated = published.get(diagnostic.code())
            )
        })
        .collect();
    if !wrong.is_empty() {
        return Err(format!(
            "{count} diagnostic(s) cite an address the reference does not publish:\n{report}",
            count = wrong.len(),
            report = wrong.join("\n")
        )
        .into());
    }
    let codes: BTreeSet<&str> = reported.iter().map(Diagnostic::code).collect();
    let wanted = BTreeSet::from([
        "font.missing-glyph",
        "font.unknown-family",
        "layout.overfull",
        "layout.region-overfull",
        "layout.regions-exhausted",
    ]);
    if codes != wanted {
        return Err(format!(
            "the fixture reaches {codes:?}, where it is to reach every diagnostic the facade \
             reports itself or republishes from a flow, and one a composition reports: {wanted:?}"
        )
        .into());
    }
    Ok(())
}

/// A core style error reaching a caller keeps its code and its message.
///
/// `LayoutError::InvalidStyle` is the one variant no facade call produces: `LayoutOptions` takes a `Style` that is already built, so the wrapper exists for the caller who builds one inside a function of their own that returns a `LayoutError`.
/// That makes the `From` conversion the whole of its public surface, and it means the arm in `message()` had no witness — a mutant deleting it fell through to `None` and every test still passed.
#[test]
fn a_style_error_keeps_its_code_and_message_through_the_facade() -> Result<(), WitnessError> {
    let Err(refused) = Style::builder().answer("classification.no-such-question", "anything")
    else {
        return Err("an unpublished question must be refused".into());
    };
    let code = refused.code();
    let message = refused.message();
    if code != "style.unknown-question" || message.is_empty() {
        return Err(WitnessError::Violation(
            "the style error lost its code or message".into(),
        ));
    }

    let carried = LayoutError::from(refused);
    if carried.code() != code
        || carried.message() != Some(message)
        || !carried.to_string().contains(message)
    {
        return Err(WitnessError::Violation(format!(
            "the facade lost the style error: {carried}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod messages {
    use std::collections::BTreeSet;
    use std::error::Error;

    use crate::{Diagnostic, LayoutError};
    use jlreq_core::{
        BlockExtent, Break, Cluster, ComposeError, Composer, CompositionLimits, Construct,
        FlowLine, Frame, InlineExtent, InputError, InvariantId, PageError, Paragraph, RegionPlan,
        Ruby, RubyKind, RubyRun, ShapedText, Size, Style, TabAlignment, TabStop, Widow,
    };

    type Entry = (&'static str, Option<&'static str>);

    fn explained_codes(entries: &[Entry]) -> Option<BTreeSet<&'static str>> {
        entries
            .iter()
            .map(|(code, message)| {
                message
                    .filter(|text| !text.trim().is_empty())
                    .map(|_| *code)
            })
            .collect()
    }

    #[test]
    fn each_code_needs_an_explanation_and_a_producer() {
        let published = Some(BTreeSet::from(["example"]));
        let explained = ("example", Some("a reason"));
        assert_eq!(explained_codes(&[explained]), published);
        assert_ne!(explained_codes(&[("example", None)]), published);
        assert_ne!(explained_codes(&[("example", Some(" "))]), published);
        assert_ne!(explained_codes(&[]), published);
        let unexpected = ("unknown", Some("another reason"));
        assert_ne!(explained_codes(&[explained, unexpected]), published);
    }

    fn wrapped<E>(cause: &E, code: &'static str, message: &'static str) -> Entry
    where
        E: Error + Clone + PartialEq + Into<LayoutError> + 'static,
    {
        let error = cause.clone().into();
        assert_eq!(
            error.source().and_then(|source| source.downcast_ref()),
            Some(cause)
        );
        assert_eq!(error.code(), code);
        assert_eq!(error.message(), Some(message));
        (error.code(), error.message())
    }

    fn styles() -> Vec<Entry> {
        use jlreq_core::style::{GroupedNumeralBeforeWestern, KinsokuLevel, RelaxationMechanism};
        let strict = || Style::builder().kinsoku_level(KinsokuLevel::VeryStrict);
        [
            strict()
                .grouped_numeral_before_western(GroupedNumeralBeforeWestern::Breakable)
                .build()
                .unwrap_err(),
            strict()
                .grouped_numeral_before_western(GroupedNumeralBeforeWestern::Unbreakable)
                .relaxation_mechanism(RelaxationMechanism::Reclassify)
                .build()
                .unwrap_err(),
            Style::builder().answer("absent", "loose").unwrap_err(),
            Style::builder()
                .answer("kinsoku.level", "absent")
                .unwrap_err(),
        ]
        .into_iter()
        .map(|error| wrapped(&error, error.code(), error.message()))
        .collect()
    }

    #[test]
    fn all_style_errors_keep_their_code_message_and_source() {
        assert_eq!(explained_codes(&styles()).unwrap().len(), 4);
    }

    const fn inline(value: i32) -> InlineExtent {
        InlineExtent::from_units(value)
    }

    fn shape(source: &str) -> ShapedText {
        let starts = source.char_indices().map(|(index, _)| index);
        let ends = starts.clone().skip(1).chain([source.len()]);
        let clusters = starts
            .zip(ends)
            .map(|(start, end)| Cluster::new(start..end, inline(1_000)));
        ShapedText::new(
            source,
            Size::square(1_000).unwrap(),
            Frame::FullEm,
            clusters,
        )
        .unwrap()
    }

    fn rejected<T: std::fmt::Debug>(attempt: Result<T, InputError>) -> Entry {
        let error = attempt.unwrap_err();
        let code = error.code().as_str();
        let reason = error.message();
        wrapped(&error, code, reason)
    }

    fn shaped_inputs() -> Vec<Entry> {
        let size = Size::square(1_000).unwrap();
        let cluster = |range| Cluster::new(range, inline(1_000));
        let full = |source, parts| ShapedText::new(source, size, Frame::FullEm, parts);
        let double = [cluster(0..3), cluster(0..3)];
        let split = [cluster(0..1), cluster(1..3)];
        vec![
            rejected(Size::square(0)),
            rejected(full("日本", [cluster(0..3)])),
            rejected(full("", [cluster(0..3)])),
            rejected(full("日本", [cluster(0..6)])),
            rejected(full("日", [Cluster::new(0..3, inline(-1))])),
            rejected(ShapedText::new("日", size, Frame::FullEm, split)),
            rejected(ShapedText::new("日本", size, Frame::FullEm, double)),
        ]
    }

    #[test]
    fn shaped_text_errors_keep_their_explanations() {
        assert_eq!(explained_codes(&shaped_inputs()).unwrap().len(), 7);
    }

    fn construct_inputs() -> Vec<Entry> {
        let builder = || Paragraph::builder(shape("日本"), inline(4_000));
        let construct = |value| rejected(builder().constructs([value]).build());
        let split_count = Paragraph::builder(shape("日本語"), inline(6_000))
            .constructs([Construct::furiwake(0..9, 2, BlockExtent::zero())])
            .build();
        let crossing = Paragraph::builder(shape("日本語組"), inline(8_000))
            .constructs([
                Construct::emphasis_dots(0..6, '・'),
                Construct::jidori(3..9, 2),
            ])
            .build();
        let empty = builder()
            .constructs([Construct::furiwake(0..6, 3, BlockExtent::zero())])
            .breaks([Break::allowed(3)])
            .build();
        vec![
            construct(Construct::emphasis_dots(0..9, '・')),
            construct(Construct::emphasis_dots(0..1, '・')),
            construct(Construct::furiwake(0..6, 0, BlockExtent::zero())),
            construct(Construct::furiwake(0..6, 2, BlockExtent::from_units(-1))),
            construct(Construct::jidori(0..6, 0)),
            rejected(crossing),
            rejected(split_count),
            rejected(empty),
        ]
    }

    fn paragraph_inputs() -> Vec<Entry> {
        let paragraph = || Paragraph::builder(shape("日本"), inline(4_000));
        let stop = TabStop::new(inline(1_000), TabAlignment::Start).unwrap();
        let tabs = Paragraph::builder(shape("日\t本\t語"), inline(8_000))
            .tab_stops([stop])
            .build();
        let inside = paragraph()
            .constructs([Construct::tate_chu_yoko(0..6)])
            .breaks([Break::allowed(3)])
            .build();
        let duplicate = paragraph()
            .breaks([Break::allowed(3), Break::mandatory(3)])
            .build();
        let outside = Paragraph::builder(shape("日本"), inline(500))
            .tab_stops([stop])
            .build();
        vec![
            rejected(Paragraph::builder(shape("日"), inline(0)).build()),
            rejected(paragraph().first_line_indent(inline(-1)).build()),
            rejected(paragraph().breaks([Break::allowed(1)]).build()),
            rejected(TabStop::new(inline(0), TabAlignment::Start)),
            rejected(paragraph().tab_stops([stop, stop]).build()),
            rejected(inside),
            rejected(duplicate),
            rejected(tabs),
            rejected(outside),
        ]
    }

    #[test]
    fn construct_and_paragraph_errors_keep_their_explanations() {
        assert_eq!(explained_codes(&construct_inputs()).unwrap().len(), 8);
        assert_eq!(explained_codes(&paragraph_inputs()).unwrap().len(), 9);
    }

    fn ruby_inputs() -> Vec<Entry> {
        let mono = |base, range| rejected(Ruby::new(RubyKind::Mono, base, shape("ル"), [range]));
        let one = RubyRun::new(0..3, 0..3);
        let two = RubyRun::new(3..6, 3..6);
        let runs = [RubyRun::new(0..1, 0..1), RubyRun::new(1..2, 1..2)];
        let reading = Ruby::new(RubyKind::Jukugo, 0..2, shape("xy"), runs).unwrap();
        let joined = ShapedText::new(
            "ab",
            Size::square(1_000).unwrap(),
            Frame::Proportional,
            [Cluster::new(0..2, inline(500))],
        )
        .unwrap();
        let split = Paragraph::builder(joined, inline(1_000))
            .constructs([Construct::ruby(reading)])
            .build();
        let bad_run = Ruby::new(
            RubyKind::Mono,
            0..2,
            shape("ル"),
            [RubyRun::new(0..2, 0..3)],
        )
        .unwrap();
        let mismatch = Paragraph::builder(shape("ab"), inline(2_000))
            .constructs([Construct::ruby(bad_run)])
            .build();
        vec![
            mono(0..0, one.clone()),
            mono(0..3, RubyRun::new(3..6, 0..3)),
            mono(0..3, RubyRun::new(0..3, 0..9)),
            rejected(Ruby::new(RubyKind::Mono, 0..3, shape("ル"), [])),
            rejected(Ruby::new(
                RubyKind::Mono,
                0..6,
                shape("ルビ"),
                [one.clone()],
            )),
            rejected(Ruby::new(RubyKind::Group, 0..6, shape("ルビ"), [one, two])),
            rejected(split),
            rejected(mismatch),
        ]
    }

    fn region_inputs() -> Vec<Entry> {
        let plan = || RegionPlan::builder(BlockExtent::from_units(1_000));
        vec![
            rejected(RegionPlan::builder(BlockExtent::zero()).build()),
            rejected(plan().line_gap(BlockExtent::from_units(-1)).build()),
            rejected(plan().count(0).build()),
        ]
    }

    #[test]
    fn ruby_and_region_errors_keep_their_explanations() {
        assert_eq!(explained_codes(&ruby_inputs()).unwrap().len(), 8);
        assert_eq!(explained_codes(&region_inputs()).unwrap().len(), 3);
    }

    fn composition_errors() -> Vec<Entry> {
        let paragraph = Paragraph::builder(shape("日本\t語"), inline(8_000))
            .breaks([Break::allowed(3), Break::allowed(6)])
            .constructs([Construct::emphasis_dots(0..3, '・')])
            .tab_stops([TabStop::new(inline(2_000), TabAlignment::Start).unwrap()])
            .build()
            .unwrap();
        let limits = CompositionLimits::DEFAULT;
        let failures = [
            limits.with_max_clusters(1),
            limits.with_max_break_candidates(1),
            limits.with_max_constructs(0),
            limits.with_max_tab_stops(0),
            limits.with_max_search_transitions(1),
        ]
        .map(|limit| {
            Composer::with_limits(limit)
                .compose(&paragraph, &Style::default())
                .unwrap_err()
        });
        let invariant = ComposeError::Invariant(InvariantId::SearchOriginMissing);
        failures
            .into_iter()
            .chain([invariant])
            .map(|error| wrapped(&error, error.code(), error.message()))
            .collect()
    }

    fn pages() -> Vec<Entry> {
        let options = super::options().unwrap();
        let call = crate::engine::preparation::CallState::new(&options);
        [
            PageError::InvalidTableAnchor,
            PageError::InvalidFootnoteAnchor,
            PageError::InvalidIllustrationAnchor,
            PageError::NoPlacement,
            PageError::TableDoesNotFit,
            PageError::LabelDoesNotFit,
        ]
        .into_iter()
        .map(|error| {
            let refusal = call.page_error(&error, options.limits);
            assert_eq!(refusal.code(), error.code());
            assert_eq!(refusal.message(), Some(error.message()));
            (refusal.code(), refusal.message())
        })
        .collect()
    }

    #[test]
    fn composition_and_page_errors_keep_their_explanations() {
        assert_eq!(explained_codes(&composition_errors()).unwrap().len(), 6);
        assert_eq!(explained_codes(&pages()).unwrap().len(), 6);
    }

    fn projection(original: &jlreq_core::Diagnostic) -> Entry {
        let diagnostic = Diagnostic::from_core(original, original.range());
        assert_eq!(diagnostic.code(), original.code());
        assert_eq!(diagnostic.message(), original.message());
        (diagnostic.code(), Some(diagnostic.message()))
    }

    fn diagnostics() -> Vec<Entry> {
        let mut rows = Vec::new();
        let comma = ShapedText::new(
            "、",
            Size::square(1_000).unwrap(),
            Frame::FullEm,
            [Cluster::new(0..3, inline(400))],
        )
        .unwrap();
        for paragraph in [
            Paragraph::builder(shape("日本"), inline(1_000)).build(),
            Paragraph::builder(shape("日"), inline(4_000))
                .widow(Widow::MinimumClusters(2))
                .build(),
            Paragraph::builder(comma, inline(4_000)).build(),
        ] {
            let layout = Composer::new()
                .compose(&paragraph.unwrap(), &Style::default())
                .unwrap();
            rows.extend(layout.diagnostics().iter().map(projection));
        }
        let line = |range| FlowLine::new(range, BlockExtent::from_units(1_000), 0).unwrap();
        let run = [line(0..3), line(3..6), line(6..9)];
        for regions in [
            RegionPlan::builder(BlockExtent::from_units(500)).build(),
            RegionPlan::builder(BlockExtent::from_units(1_000))
                .count(1)
                .build(),
        ] {
            let flowed = jlreq_core::flow(&run, &regions.unwrap()).unwrap();
            rows.extend(flowed.diagnostics().iter().map(projection));
        }
        rows
    }

    #[test]
    fn every_published_core_code_has_a_facade_explanation() {
        let mut rows = styles();
        rows.extend(shaped_inputs());
        rows.extend(construct_inputs());
        rows.extend(paragraph_inputs());
        rows.extend(ruby_inputs());
        rows.extend(region_inputs());
        rows.extend(composition_errors());
        rows.extend(pages());
        rows.extend(diagnostics());
        let observed = explained_codes(&rows).expect("each failure has an explanation");
        if !super::reference_is_present().unwrap() {
            return;
        }
        let path = super::workspace_root().join("docs/error-codes.md");
        let table = std::fs::read_to_string(path).unwrap();
        let published = table
            .lines()
            .filter_map(|line| line.strip_prefix("| `")?.split_once('`'))
            .map(|(code, _)| code)
            .filter(|code| {
                ["input.", "style.", "compose.", "layout."]
                    .iter()
                    .any(|prefix| code.starts_with(prefix))
            })
            .collect::<BTreeSet<_>>();
        assert_eq!(observed, published);
    }
}

#[test]
fn an_option_witness_requires_a_rejected_setting() {
    let code = "option.line-extent";
    let unrelated = LayoutError::invalid_document(code, None, "wrong category");
    assert_eq!(option_code(Err::<(), _>(unrelated)), None);
    assert_eq!(option_code(Ok(())), None);
    let refused = jlreq::LineExtent::try_new(crate::units::zero());
    assert_eq!(option_code(refused).as_deref(), Some(code));
}

#[test]
fn packaged_witnesses_exercise_each_option_once() {
    let mut names = BTreeSet::new();
    for (name, produced) in witnesses().expect("the witness inputs are complete") {
        if name.starts_with("option.") {
            assert!(names.insert(name));
            assert_eq!(produced.as_deref(), Some(name));
        }
    }
    assert!(names.contains("option.line-extent"));
}

#[test]
fn every_published_code_is_produced_by_some_input() -> Result<(), WitnessError> {
    if !reference_is_present()? {
        return Ok(());
    }
    let documented = documented()?;
    let published_options = documented
        .iter()
        .filter(|code| code.starts_with("option."))
        .cloned()
        .collect::<BTreeSet<_>>();
    let witnesses = witnesses()?;
    let mut wrong = Vec::new();
    let mut reached = BTreeSet::new();
    for (code, produced) in &witnesses {
        match produced {
            Some(produced) if produced == code => {
                reached.insert(produced.clone());
            },
            Some(produced) => {
                reached.insert(produced.clone());
                wrong.push(format!("`{code}` produced `{produced}` instead"));
            },
            None => wrong.push(format!("`{code}` produced no error at all")),
        }
    }
    let rejected_options = reached
        .iter()
        .filter(|code| code.starts_with("option."))
        .cloned()
        .collect::<BTreeSet<_>>();
    if rejected_options != published_options {
        wrong.push(format!(
            "Rejected options {rejected_options:?} differ from published options {published_options:?}"
        ));
    }
    if !wrong.is_empty() {
        return Err(WitnessError::Violation(format!(
            "{count} witness(es) no longer reach their code:\n{report}",
            count = wrong.len(),
            report = wrong.join("\n")
        )));
    }
    reached.extend(diagnosed()?);

    let exempt: BTreeSet<String> = UNWITNESSED
        .iter()
        .map(|(code, _)| (*code).to_owned())
        .collect();
    let unreachable: Vec<&str> = documented
        .difference(&reached)
        .filter(|code| !exempt.contains(*code))
        .map(String::as_str)
        .collect();
    if !unreachable.is_empty() {
        return Err(WitnessError::Violation(format!(
            "Give each published code in {report} a witness or a reason in UNWITNESSED.",
            report = unreachable.join(", ")
        )));
    }

    for (code, reason) in UNWITNESSED {
        if !documented.contains(code) {
            return Err(WitnessError::Violation(format!(
                "`{code}` is exempted ({reason}) but docs/error-codes.md does not publish it"
            )));
        }
        if reached.contains(code) {
            return Err(WitnessError::Violation(format!(
                "`{code}` is exempted ({reason}) and something reached it; delete the exemption"
            )));
        }
    }
    Ok(())
}
