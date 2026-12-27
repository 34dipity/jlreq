// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! One file that composes the same layout again.
//!
//! A layout disagreement is only actionable when it can be reproduced, and everything a `TextLayout` was made of is spread across three places: the [`Document`], the [`LayoutOptions`], and the faces the [`FontLibrary`] held.
//! The conformance protocol carries none of it — a protocol request begins at shaped clusters, which is one whole layer below "this text, in this font, at this measure" — so until now a reporter had to retype the conditions into an issue and hope they had them all.
//!
//! Use `jlreq.replay/1` for continuous text and `jlreq.replay/2` for documents with a page grid or named paragraphs.
//! Replace `line-extent` with `characters-per-line`, `lines-per-column`, `columns`, and `column-gap` for pages.
//! Page grids accept `orphan-minimum-lines` and `widow-minimum-lines` from 1 to 65535, with a default of 1.
//! The grid uses the font size as its character size.
//! It is written by [`write()`], read by [`read()`], and composed again by [`Bundle::replay`].
//!
//! # What it carries, and what it deliberately does not
//!
//! The document and the options are carried exactly.
//! Every geometric value is written as the 26.6 integer the crate actually holds rather than as the decimal a caller passed,
//! because the decimal is the lossy end of that pair and a replay that rounded would be reproducing a different layout.
//! Every composition policy is written as its own published question and answer from `spec/derived/questions.tsv`, through [`jlreq_core::Style::answers`], so the file states the policy in the specification's vocabulary rather than in this crate's field names.
//!
//! Font **bytes** are not carried.
//! Most faces cannot be redistributed, and a bundle that embedded them would be undeliverable exactly when it was most needed.
//! Face identity includes family, style, face index, byte length, SHA-256, selected default variation axes, and synthetic rendering state.
//! Registration order, primary selection, and fallback priority are retained too: [`Bundle::matches_fonts`] checks the entire supplied library, and [`Bundle::mismatched_faces`] explains differences against captured faces.
//!
//! The resulting `TextLayout` is not carried either.
//! It is a function of everything above,
//! and a file that stated it twice would be two carriers for one fact ([ADR 0019](https://github.com/34dipity/jlreq/blob/main/docs/adr/0019-one-fact-one-carrier.md)).
//! [`Bundle::replay`] produces it.
//!
//! # The format
//!
//! A version line, then one record per line, each a keyword and space-separated `name=value` fields.
//! `#` begins a comment.
//! A string value is double-quoted with `\\`,
//! `\"`, `\n`, `\r` and `\t` escapes; every other character is written through, so the Japanese in a document stays readable.
//! Face records preserve registration order.
//! Other records may appear in any order except that a `text` record must precede anything that names a byte range.
//! Face fields `primary`, `fallback`, `variations`, `embolden`, and `skew` preserve selection and rendering state.
//! A fallback rank is zero-based; a skew is an integer in 26.6 degrees; variations are comma-separated `hex-tag:26.6-value` settings, with four tag bytes encoded as eight hex digits so punctuation and trailing spaces survive.
//! Legacy faces without those fields mean the first registration is primary, fallback follows registration order, and selected axes and synthesis are empty.
//!
//! ```text
//! jlreq.replay/1
//! text "本当ですか？そうです。"
//! option line-extent=25600 font-size=1024 writing-mode=horizontal-tb alignment=start
//! policy kinsoku.level=strict
//! face family="Noto Sans JP" weight=400 width=100 slant=normal index=0 bytes=123456 \
//!   sha256=e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855
//! span 0..33 role=plain frame=auto
//! construct ruby kind=mono base=0..6 annotation="ほんとう" runs=0..6:0..12
//! ```

mod parallel;
mod shrink;

pub use shrink::{DEFAULT_ATTEMPTS, Shrunk, shrink, shrink_within};

use crate::document::{DocumentConstruct, TextRole};
use crate::options::EmFraction;
use crate::units::{MAX_UNITS_26_6, Positive26_6, to_f32};
use crate::{
    Alignment, BaseDirection, Document, DocumentBuilder, FontLibrary, FontSize, FontSlant,
    FontStyle, FontSynthesis, FontVariation, GridCounts, LayoutError, LayoutOptions, LineExtent,
    MetricsFrame, OpenTypeFeature, OpenTypeTag, OptionKind, PageFormat, ParagraphStyle,
    ResourceLimits, RubyKind, RubyRun, RubyScale, ScriptPosition, SpanStyle, TabAlignment, TabStop,
    TextLayout, Widow, WritingMode,
};

/// Version line for a legacy continuous bundle.
pub const FORMAT: &str = "jlreq.replay/1";
/// Version line for a document with continuous or paginated text.
pub const DOCUMENT_FORMAT: &str = "jlreq.replay/2";
const NORMAL_WEIGHT: u16 = FontStyle::NORMAL.weight();
const NORMAL_WIDTH: u16 = FontStyle::NORMAL.width();

/// One face the bundle was composed with, by identity rather than by bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Face {
    family: String,
    style: FontStyle,
    index: u32,
    bytes: usize,
    digest: [u8; 32],
    selection: FaceSelection,
    default_variations: Vec<FontVariation>,
    synthesis: FontSynthesis,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FaceSelection {
    primary: bool,
    fallback: usize,
}

impl Face {
    /// The family name the library held the face under.
    #[must_use]
    pub fn family(&self) -> &str {
        &self.family
    }

    /// The weight, width and slant the face was registered with.
    #[must_use]
    pub const fn style(&self) -> FontStyle {
        self.style
    }

    /// Which face of a collection it was.
    #[must_use]
    pub const fn face_index(&self) -> u32 {
        self.index
    }

    /// How many bytes the face data was.
    #[must_use]
    pub const fn byte_length(&self) -> usize {
        self.bytes
    }

    /// The SHA-256 of the face data, which is what makes the identity exact.
    #[must_use]
    pub const fn digest(&self) -> [u8; 32] {
        self.digest
    }

    /// Whether `resource` has the same face identity and selected rendering state.
    ///
    /// Selection priority belongs to the library and is checked by [`Bundle::matches_fonts`].
    #[must_use]
    pub fn matches(&self, resource: &crate::FontResource) -> bool {
        self.family == resource.family()
            && self.style == resource.style()
            && self.index == resource.face_index()
            && self.bytes == resource.bytes().len()
            && self.digest == sha256::digest(resource.bytes())
            && self.default_variations == resource.default_variations()
            && self.synthesis == resource.synthesis()
    }

    fn matches_registration(&self, fonts: &FontLibrary, registration: usize) -> bool {
        fonts.fonts().get(registration).is_some_and(|resource| {
            self.matches(resource)
                && self.selection.primary == (fonts.primary() == Some(resource.id()))
                && self.selection.fallback == fonts.fallback_rank(resource.id())
        })
    }
}

/// A document, its options, and the faces it was composed with.
#[derive(Debug, Clone, PartialEq)]
pub struct Bundle {
    document: Document,
    options: LayoutOptions,
    faces: Vec<Face>,
}

impl Bundle {
    /// The document, exactly as it was written.
    #[must_use]
    pub const fn document(&self) -> &Document {
        &self.document
    }

    /// The options, exactly as they were written.
    #[must_use]
    pub const fn options(&self) -> &LayoutOptions {
        &self.options
    }

    /// The faces the bundle was composed with, in the library's own order.
    #[must_use]
    pub fn faces(&self) -> &[Face] {
        &self.faces
    }

    /// Compose the bundle again against a library the caller supplies.
    ///
    /// # Errors
    ///
    /// Whatever [`crate::layout_document`] returns for this document and these options.
    pub fn replay(&self, fonts: &FontLibrary) -> Result<TextLayout, LayoutError> {
        crate::layout_document(&self.document, fonts, self.options.clone())
    }

    /// Whether the supplied library has exactly the captured font state.
    ///
    /// This checks registration count and order, primary and fallback selection, face identity, default variation axes, and synthetic rendering state.
    /// An empty captured library matches only an empty supplied library.
    #[must_use]
    pub fn matches_fonts(&self, fonts: &FontLibrary) -> bool {
        self.faces.len() == fonts.len()
            && self
                .faces
                .iter()
                .enumerate()
                .all(|(registration, face)| face.matches_registration(fonts, registration))
    }

    /// Captured registrations whose face, rendering state, or selection priority differs.
    ///
    /// Extra registrations mark every captured face as mismatched.
    /// A bundle without captured faces has no face to return, even against a nonempty library; use [`Self::matches_fonts`] for the complete identity check.
    #[must_use]
    pub fn mismatched_faces(&self, fonts: &FontLibrary) -> Vec<&Face> {
        self.faces
            .iter()
            .enumerate()
            .filter(|(registration, face)| {
                fonts.len() > self.faces.len() || !face.matches_registration(fonts, *registration)
            })
            .map(|(_, face)| face)
            .collect()
    }
}

/// Write a bundle that composes this layout again.
#[must_use]
pub fn write(document: &Document, options: &LayoutOptions, fonts: &FontLibrary) -> String {
    let format = if options.page_format.is_some()
        || !document.blocks().is_empty()
        || document.page_labels().is_some()
    {
        DOCUMENT_FORMAT
    } else {
        FORMAT
    };
    write_bundle(format, document, options, fonts)
}

/// Write a document bundle, including for a continuous layout.
#[must_use]
pub fn write_document(document: &Document, options: &LayoutOptions, fonts: &FontLibrary) -> String {
    write_bundle(DOCUMENT_FORMAT, document, options, fonts)
}

fn write_bundle(
    format: &str,
    document: &Document,
    options: &LayoutOptions,
    fonts: &FontLibrary,
) -> String {
    let mut out = String::from(format);
    out.push('\n');
    write_text(&mut out, document.text());
    write_options(&mut out, options);
    write_faces(&mut out, fonts);
    write_records(&mut out, document);
    out
}

/// Read a bundle written by [`write()`] or [`write_document()`].
///
/// # Errors
///
/// `replay.unknown-format` when the version line is absent or is a version this crate does not read, `replay.malformed-record` when a record is not the shape its keyword requires,
/// `replay.unknown-field` when a record names a field this version has no meaning for, and whatever [`DocumentBuilder::build`] or an option setter returns for content that parses but is not valid.
pub fn read(text: &str) -> Result<Bundle, LayoutError> {
    let mut lines = text.lines();
    let version = lines.next().map(str::trim).unwrap_or_default();
    let mut reader = Reader::new();
    match version {
        FORMAT => {},
        DOCUMENT_FORMAT => reader.document_format = true,
        _ => return Err(unknown_format()),
    }
    for line in lines {
        reader.record(line)?;
    }
    reader.finish()
}

fn write_text(out: &mut String, text: &str) {
    out.push_str(RecordKind::Text.name());
    out.push(' ');
    quote(out, text);
    out.push('\n');
}

fn write_line_minima(out: &mut String, format: PageFormat) {
    for (key, count) in [
        (OptionField::OrphanLines, format.orphan()),
        (OptionField::WidowLines, format.widow()),
    ] {
        if count.get() != 1 {
            field_i32(out, key, i32::from(count.get()));
        }
    }
}

fn write_options(out: &mut String, options: &LayoutOptions) {
    out.push_str(RecordKind::Option.name());
    if let Some(format) = options.page_format {
        field_i32(out, OptionField::Characters, format.characters_per_line());
        field_i32(out, OptionField::Lines, format.lines_per_column());
        field_i32(out, OptionField::Columns, format.columns());
        field_i32(
            out,
            OptionField::ColumnGap,
            crate::units::raw_inline_extent(format.grid.column_gap()),
        );
        write_line_minima(out, format);
        if let Some(area) = format.parallel_area() {
            parallel::write(out, area);
        }
    } else {
        field_i32(out, OptionField::LineExtent, options.line_extent.raw());
    }
    field_i32(out, OptionField::FontSize, options.font_size.raw());
    field_name(
        out,
        OptionField::WritingMode,
        writing_mode_name(options.writing_mode),
    );
    field_name(
        out,
        OptionField::Alignment,
        alignment_name(options.alignment),
    );
    field_name(
        out,
        OptionField::BaseDirection,
        base_direction_name(options.base_direction),
    );
    field_i32(out, OptionField::LineGap, options.line_gap);
    field_usize(out, OptionField::TabWidth, usize::from(options.tab_width));
    field_i32(out, OptionField::FirstLineIndent, options.first_line_indent);
    write_widow(out, OptionField::Widow, options.widow);
    field_usize(
        out,
        OptionField::RubyInline,
        usize::from(options.ruby_scale.inline),
    );
    field_usize(
        out,
        OptionField::RubyBlock,
        usize::from(options.ruby_scale.block),
    );
    field_quoted(out, OptionField::Language, &options.language);
    out.push('\n');

    for feature in &options.features {
        out.push_str(RecordKind::Feature.name());
        out.push(' ');
        out.push_str(&tag_text(feature.tag));
        out.push('=');
        out.push_str(&feature.value.to_string());
        out.push('\n');
    }
    for variation in &options.variations {
        out.push_str(RecordKind::Variation.name());
        out.push(' ');
        out.push_str(&tag_text(variation.tag));
        out.push('=');
        out.push_str(&variation.value.to_string());
        out.push('\n');
    }
    for stop in &options.tab_stops {
        out.push_str(RecordKind::TabStop.name());
        field_i32(out, TabStopField::Position, stop.position.raw());
        field_name(
            out,
            TabStopField::Alignment,
            &tab_alignment_name(stop.alignment),
        );
        out.push('\n');
    }

    write_limits(out, options.limits);
    write_policy(out, options);
}

fn write_limits(out: &mut String, limits: ResourceLimits) {
    out.push_str(RecordKind::Limits.name());
    for (name, value) in [
        (LimitField::InputBytes, limits.input_bytes),
        (LimitField::Fonts, limits.fonts),
        (LimitField::FontBytes, limits.font_bytes),
        (LimitField::Paragraphs, limits.paragraphs),
        (LimitField::Runs, limits.runs),
        (LimitField::Glyphs, limits.glyphs),
        (LimitField::Constructs, limits.constructs),
        (LimitField::CoreOperations, limits.core_operations),
    ] {
        field_usize(out, name, value);
    }
    out.push('\n');
}

fn write_policy(out: &mut String, options: &LayoutOptions) {
    for (question, answer) in options.style.answers() {
        out.push_str(RecordKind::Policy.name());
        out.push(' ');
        out.push_str(question);
        out.push('=');
        out.push_str(answer);
        out.push('\n');
    }
}

fn write_widow<K: Named>(out: &mut String, field: K, widow: Widow) {
    field_start(out, field);
    match widow {
        Widow::Allow => out.push_str("allow"),
        Widow::MinimumClusters(minimum) => out.push_str(&minimum.to_string()),
    }
}

fn write_faces(out: &mut String, fonts: &FontLibrary) {
    for resource in fonts.fonts() {
        out.push_str(RecordKind::Face.name());
        field_quoted(out, FaceField::Family, resource.family());
        field_usize(
            out,
            FaceField::Weight,
            usize::from(resource.style().weight()),
        );
        field_usize(out, FaceField::Width, usize::from(resource.style().width()));
        field_name(out, FaceField::Slant, slant_name(resource.style().slant()));
        field_u32(out, FaceField::Index, resource.face_index());
        field_usize(out, FaceField::Bytes, resource.bytes().len());
        field_start(out, FaceField::Sha256);
        out.push_str(&hex(&sha256::digest(resource.bytes())));
        field_name(
            out,
            FaceField::Primary,
            if fonts.primary() == Some(resource.id()) {
                "true"
            } else {
                "false"
            },
        );
        field_usize(out, FaceField::Fallback, fonts.fallback_rank(resource.id()));
        field_name(
            out,
            FaceField::Embolden,
            if resource.synthesis().embolden() {
                "true"
            } else {
                "false"
            },
        );
        field_i32(
            out,
            FaceField::Skew,
            resource.synthesis().skew_26_6().unwrap_or_default(),
        );
        if !resource.default_variations().is_empty() {
            field_start(out, FaceField::Variations);
            for (at, variation) in resource.default_variations().iter().enumerate() {
                if at > 0 {
                    out.push(',');
                }
                out.push_str(&hex(&variation.tag().bytes()));
                out.push(':');
                out.push_str(&variation.value_26_6().to_string());
            }
        }
        out.push('\n');
    }
}

fn write_labels(out: &mut String, labels: &crate::PageLabels) {
    out.push_str(RecordKind::Labels.name());
    field_i32(out, LabelField::Size, labels.size.raw());
    if let Some(odd) = labels.odd.as_deref() {
        field_quoted(out, LabelField::Odd, odd);
    }
    if let Some(even) = labels.even.as_deref() {
        field_quoted(out, LabelField::Even, even);
    }
    for (field, pages) in [
        (LabelField::OmitHeadsOn, &labels.hidden_heads),
        (LabelField::OmitNumbersOn, &labels.hidden_numbers),
        (LabelField::BottomCenterNumbersOn, &labels.centered_numbers),
    ] {
        if !pages.is_empty() {
            field_start(out, field);
            for (i, n) in pages.iter().enumerate() {
                if i != 0 {
                    out.push(',');
                }
                out.push_str(&n.to_string());
            }
        }
    }
    if labels.positions.0 != crate::LabelPosition::TopOuter {
        field_name(out, LabelField::HeadPosition, labels.positions.0.name());
    }
    if labels.positions.1 != crate::LabelPosition::BottomOuter {
        field_name(out, LabelField::NumberPosition, labels.positions.1.name());
    }
    if !labels.show_numbers {
        field_name(out, LabelField::Numbers, "hide");
    }
    if labels.allow_adjacent {
        field_name(out, LabelField::NumberClearance, "overlap");
    }
    if labels.narrow {
        field_name(out, LabelField::PairSpacing, "one-and-half");
    }
    match labels.inset {
        crate::pages::LabelInset::Automatic => {},
        crate::pages::LabelInset::OneEm => field_name(out, LabelField::Inset, "one-em"),
        crate::pages::LabelInset::Flush => field_name(out, LabelField::Inset, "flush"),
    }
    if let Some(gap) = labels.gap {
        field_i32(out, LabelField::Gap, crate::units::raw_block_extent(gap));
    }
    out.push('\n');
}

fn write_records(out: &mut String, document: &Document) {
    if let Some(labels) = document.page_labels() {
        write_labels(out, labels);
    }
    for block in document.blocks() {
        out.push_str(RecordKind::Block.name());
        field_range(out, BlockField::Range, &block.range);
        field_quoted(out, BlockField::Id, block.id());
        if let Some(anchor) = block.footnote() {
            field_quoted(out, BlockField::Target, anchor.block_id());
            field_usize(out, BlockField::Offset, anchor.offset());
        }
        if let Some(anchor) = block.sidenote() {
            field_quoted(out, BlockField::Sidenote, anchor.block_id());
            field_usize(out, BlockField::Offset, anchor.offset());
        }
        if let Some(anchor) = block.parallel_note() {
            field_quoted(out, BlockField::Parallel, anchor.block_id());
            field_usize(out, BlockField::Offset, anchor.offset());
        }
        if let Some(note) = block.endnote() {
            write_endnote(out, note);
        }
        if let Some(title) = block.inline_heading() {
            write_inline_heading(out, title);
        }
        if let Some(heading) = block.heading() {
            field_i32(out, BlockField::Span, heading.line_span());
            if let Some(span) = block.spanning_heading() {
                field_i32(out, BlockField::Columns, span.columns());
                if let Some(start) = span.requested_column() {
                    field_i32(out, BlockField::FirstColumn, start);
                }
            }
            field_name(out, BlockField::Start, heading.start().name());
            field_name(
                out,
                BlockField::Even,
                if heading.moves_from_even_page() {
                    "move"
                } else {
                    "keep"
                },
            );
        }
        out.push('\n');
    }
    write_images(out, document);
    write_tables(out, document);
    write_spans(out, document);
    write_paragraphs(out, document);
    write_breaks(out, document);
    for construct in &document.constructs {
        write_construct(out, construct);
    }
}

fn write_endnote(out: &mut String, note: &crate::Endnote) {
    field_quoted(out, BlockField::Endnote, note.anchor().block_id());
    field_usize(out, BlockField::Offset, note.anchor().offset());
    if let Some(count) = note.format.first_line_characters() {
        field_i32(out, BlockField::FirstLine, count);
    }
    if note.format.continuation_indent() == 1_i32 {
        field_i32(out, BlockField::Continuation, 1);
    }
    if let Some(gap) = note.format.requested_line_gap() {
        field_i32(
            out,
            BlockField::LineGap,
            crate::units::raw_block_extent(gap),
        );
    }
}

fn write_inline_heading(out: &mut String, title: crate::InlineHeading) {
    use crate::units::{raw_block_extent, raw_inline_extent};

    field_name(
        out,
        BlockField::Heading,
        if title.is_cut_in() {
            "cut-in"
        } else {
            "run-in"
        },
    );
    if let Some(gap) = title.gap() {
        field_i32(out, BlockField::Gap, raw_inline_extent(gap));
    }
    if let Some((indent, line_gap)) = title.cut_in_spacing() {
        field_i32(out, BlockField::Indent, raw_inline_extent(indent));
        field_i32(out, BlockField::LineGap, raw_block_extent(line_gap));
    }
    if title.uses_compact_foot() {
        field_name(out, BlockField::Compact, "true");
    }
}

fn write_tables(out: &mut String, document: &Document) {
    use TableField as Key;
    for (name, anchor, t) in document.tables() {
        out.push_str(RecordKind::Table.name());
        field_quoted(out, Key::Id, name);
        field_quoted(out, Key::Target, anchor.block_id());
        field_usize(out, Key::Offset, anchor.offset());
        field_i32(out, Key::Inline, crate::units::raw_inline_extent(t.inline));
        for (field, lines) in [
            (Key::Rows, &t.rows),
            (Key::Header, &t.header),
            (Key::Caption, &t.caption),
        ] {
            if lines.is_empty() {
                continue;
            }
            field_start(out, field);
            for (i, &depth) in lines.iter().enumerate() {
                if i != 0 {
                    out.push(',');
                }
                out.push_str(&crate::units::raw_block_extent(depth).to_string());
            }
        }
        if let Some(gap) = t.gap {
            field_i32(out, Key::Gap, crate::units::raw_block_extent(gap));
        }
        if t.repeat {
            field_name(out, Key::Repeat, "every");
        }
        if t.both {
            field_name(out, Key::Rules, "both");
        }
        out.push('\n');
    }
}

fn write_images(out: &mut String, document: &Document) {
    for (name, anchor, item) in document.illustrations() {
        out.push_str(RecordKind::Illustration.name());
        field_quoted(out, ImageField::Id, name);
        field_quoted(out, ImageField::Target, anchor.block_id());
        field_usize(out, ImageField::Offset, anchor.offset());
        field_i32(
            out,
            ImageField::Inline,
            crate::units::raw_inline_extent(item.size.inline()),
        );
        field_i32(
            out,
            ImageField::Block,
            crate::units::raw_block_extent(item.size.block()),
        );
        match item.flow {
            crate::document::PictureFlow::Wrap { side, clearance } => {
                let side = if side == crate::IllustrationSide::InlineStart {
                    "inline-start"
                } else {
                    "inline-end"
                };
                field_name(out, ImageField::Side, side);
                if let Some((gap, minimum)) = clearance {
                    field_i32(out, ImageField::Gap, crate::units::raw_inline_extent(gap));
                    field_i32(out, ImageField::Cells, minimum);
                }
            },
            crate::document::PictureFlow::Relative { inside, outside } => {
                field_i32(out, ImageField::Inside, inside);
                field_i32(out, ImageField::Outside, outside);
            },
        }
        out.push('\n');
    }
}

fn write_spans(out: &mut String, document: &Document) {
    for (range, style) in document.spans() {
        out.push_str(RecordKind::Span.name());
        out.push(' ');
        write_range(out, &range);
        if !style.families.is_empty() {
            field_start(out, SpanField::Families);
            for (at, family) in style.families.iter().enumerate() {
                if at > 0 {
                    out.push(',');
                }
                quote(out, family);
            }
        }
        field_usize(
            out,
            SpanField::Weight,
            usize::from(style.font_style.weight()),
        );
        field_usize(out, SpanField::Width, usize::from(style.font_style.width()));
        field_name(out, SpanField::Slant, slant_name(style.font_style.slant()));
        if let Some(size) = style.font_size {
            field_i32(out, SpanField::Size, size.raw());
        }
        if let Some(language) = style.language.as_deref() {
            field_quoted(out, SpanField::Language, language);
        }
        field_name(out, SpanField::Role, role_name(style.role));
        field_name(out, SpanField::Frame, frame_name(style.frame));
        field_usize(out, SpanField::InlineScale, usize::from(style.scale.inline));
        field_usize(out, SpanField::BlockScale, usize::from(style.scale.block));
        write_features(out, &style.features, &style.variations);
        out.push('\n');
    }
}

fn write_paragraphs(out: &mut String, document: &Document) {
    for (range, style) in document.paragraph_styles() {
        out.push_str(RecordKind::ParagraphStyle.name());
        out.push(' ');
        write_range(out, &range);
        if let Some(extent) = style.line_extent {
            field_i32(out, ParagraphField::LineExtent, extent.raw());
        }
        if let Some(alignment) = style.alignment {
            field_name(out, ParagraphField::Alignment, alignment_name(alignment));
        }
        if let Some(indent) = style.first_line_indent {
            field_i32(out, ParagraphField::FirstLineIndent, indent);
        }
        if let Some(widow) = style.widow {
            write_widow(out, ParagraphField::Widow, widow);
        }
        if style.tab_stops.is_some() {
            field_name(out, ParagraphField::TabStops, "stated");
        }
        out.push('\n');
        for stop in style.tab_stops.iter().flatten() {
            out.push_str(RecordKind::ParagraphTabStop.name());
            out.push(' ');
            write_range(out, &range);
            field_i32(out, TabStopField::Position, stop.position.raw());
            field_name(
                out,
                TabStopField::Alignment,
                &tab_alignment_name(stop.alignment),
            );
            out.push('\n');
        }
        if let Some(policy) = style.style.as_ref() {
            for (question, answer) in policy.answers() {
                out.push_str(RecordKind::ParagraphPolicy.name());
                out.push(' ');
                write_range(out, &range);
                out.push(' ');
                out.push_str(question);
                out.push('=');
                out.push_str(answer);
                out.push('\n');
            }
        }
    }
}

fn write_breaks(out: &mut String, document: &Document) {
    for (kind, offsets) in [
        (BreakKind::Mandatory, document.mandatory_breaks()),
        (BreakKind::Discretionary, document.discretionary_breaks()),
        (BreakKind::Prohibited, document.prohibited_breaks()),
    ] {
        for offset in offsets {
            out.push_str(RecordKind::Break.name());
            out.push(' ');
            out.push_str(kind.name());
            out.push(' ');
            out.push_str(&offset.to_string());
            out.push('\n');
        }
    }
}

fn write_features(out: &mut String, features: &[OpenTypeFeature], variations: &[FontVariation]) {
    if !features.is_empty() {
        field_start(out, SpanField::Features);
        for (at, feature) in features.iter().enumerate() {
            if at > 0 {
                out.push(',');
            }
            out.push_str(&tag_text(feature.tag));
            out.push(':');
            out.push_str(&feature.value.to_string());
        }
    }
    if !variations.is_empty() {
        field_start(out, SpanField::Variations);
        for (at, variation) in variations.iter().enumerate() {
            if at > 0 {
                out.push(',');
            }
            out.push_str(&tag_text(variation.tag));
            out.push(':');
            out.push_str(&variation.value.to_string());
        }
    }
}

fn write_construct(out: &mut String, construct: &DocumentConstruct) {
    match construct {
        DocumentConstruct::Ruby {
            kind,
            base,
            annotation,
            runs,
            scale,
        } => {
            write_construct_kind(out, ConstructKind::Ruby);
            field_name(out, RubyField::Kind, ruby_kind_name(*kind));
            field_range(out, RubyField::Base, base);
            field_quoted(out, RubyField::Annotation, annotation);
            if let Some(scale) = scale {
                field_usize(out, RubyField::InlineScale, usize::from(scale.inline));
                field_usize(out, RubyField::BlockScale, usize::from(scale.block));
            }
            if !runs.is_empty() {
                field_start(out, RubyField::Runs);
                for (at, run) in runs.iter().enumerate() {
                    if at > 0 {
                        out.push(',');
                    }
                    write_range(out, &run.base());
                    out.push(':');
                    write_range(out, &run.annotation());
                }
            }
        },
        DocumentConstruct::TateChuYoko(range) => {
            write_construct_kind(out, ConstructKind::TateChuYoko);
            field_range(out, RangeField::Range, range);
        },
        DocumentConstruct::Emphasis { range, mark } => {
            write_construct_kind(out, ConstructKind::Emphasis);
            field_range(out, MarkField::Range, range);
            field_quoted(out, MarkField::Mark, mark.encode_utf8(&mut [0_u8; 4]));
        },
        DocumentConstruct::Warichu(range) => {
            write_construct_kind(out, ConstructKind::Warichu);
            field_range(out, RangeField::Range, range);
        },
        DocumentConstruct::Furiwake {
            range,
            columns,
            line_gap,
        } => {
            write_construct_kind(out, ConstructKind::Furiwake);
            field_range(out, FuriwakeField::Range, range);
            field_usize(out, FuriwakeField::Columns, usize::from(*columns));
            field_i32(out, FuriwakeField::LineGap, *line_gap);
        },
        DocumentConstruct::Jidori { range, cells } => {
            write_construct_kind(out, ConstructKind::Jidori);
            field_range(out, JidoriField::Range, range);
            field_usize(out, JidoriField::Cells, usize::from(*cells));
        },
        DocumentConstruct::ReferenceMark { range, mark } => {
            write_construct_kind(out, ConstructKind::ReferenceMark);
            field_range(out, MarkField::Range, range);
            field_quoted(out, MarkField::Mark, mark);
        },
        DocumentConstruct::Script {
            range,
            annotation,
            position,
        } => {
            write_construct_kind(out, ConstructKind::Script);
            field_range(out, ScriptField::Range, range);
            field_quoted(out, ScriptField::Annotation, annotation);
            field_name(out, ScriptField::Position, script_position_name(*position));
        },
        DocumentConstruct::Formula(range) => {
            write_construct_kind(out, ConstructKind::Formula);
            field_range(out, RangeField::Range, range);
        },
    }
    out.push('\n');
}

fn write_range(out: &mut String, range: &core::ops::Range<usize>) {
    out.push_str(&range.start.to_string());
    out.push_str("..");
    out.push_str(&range.end.to_string());
}

fn write_construct_kind(out: &mut String, kind: ConstructKind) {
    out.push_str(RecordKind::Construct.name());
    out.push(' ');
    out.push_str(kind.name());
}

fn field_start<K: Named>(out: &mut String, field: K) {
    out.push(' ');
    out.push_str(field.name());
    out.push('=');
}

fn field_i32<K: Named>(out: &mut String, field: K, value: i32) {
    field_start(out, field);
    out.push_str(&value.to_string());
}

fn field_usize<K: Named>(out: &mut String, field: K, value: usize) {
    field_start(out, field);
    out.push_str(&value.to_string());
}

fn field_u32<K: Named>(out: &mut String, field: K, value: u32) {
    field_start(out, field);
    out.push_str(&value.to_string());
}

fn field_name<K: Named>(out: &mut String, field: K, value: &str) {
    field_start(out, field);
    out.push_str(value);
}

fn field_quoted<K: Named>(out: &mut String, field: K, value: &str) {
    field_start(out, field);
    quote(out, value);
}

fn field_range<K: Named>(out: &mut String, field: K, value: &core::ops::Range<usize>) {
    field_start(out, field);
    write_range(out, value);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Escape {
    Literal(char),
    Escaped(char),
}

const fn escape(character: char) -> Escape {
    match character {
        '"' => Escape::Escaped('"'),
        '\\' => Escape::Escaped('\\'),
        '\n' => Escape::Escaped('n'),
        '\r' => Escape::Escaped('r'),
        '\t' => Escape::Escaped('t'),
        _ => Escape::Literal(character),
    }
}

const fn unescape(character: char) -> Option<char> {
    match character {
        'n' => Some('\n'),
        'r' => Some('\r'),
        't' => Some('\t'),
        '"' => Some('"'),
        '\\' => Some('\\'),
        _ => None,
    }
}

fn quote(out: &mut String, value: &str) {
    out.push('"');
    for character in value.chars() {
        match escape(character) {
            Escape::Literal(character) => out.push(character),
            Escape::Escaped(character) => {
                out.push('\\');
                out.push(character);
            },
        }
    }
    out.push('"');
}

fn hex(bytes: &[u8]) -> String {
    const NIBBLE_BITS: i32 = 4;
    const LOW_NIBBLE: u8 = 0x0f;
    const HEX_DIGITS_PER_BYTE: usize = 2;
    const HEX_RADIX: u32 = 16;
    let mut out = String::with_capacity(
        bytes
            .len()
            .checked_mul(HEX_DIGITS_PER_BYTE)
            .unwrap_or_default(),
    );
    for byte in bytes {
        out.push(char::from_digit(u32::from(byte >> NIBBLE_BITS), HEX_RADIX).unwrap_or('0'));
        out.push(char::from_digit(u32::from(byte & LOW_NIBBLE), HEX_RADIX).unwrap_or('0'));
    }
    out
}

macro_rules! vocabulary {
    ($name:ident, $from:ident, $type:ty, $($text:literal => $value:path),+ $(,)?) => {
        const fn $name(value: $type) -> &'static str {
            match value {
                $($value => $text,)+
            }
        }

        fn $from(text: &str) -> Option<$type> {
            match text {
                $($text => Some($value),)+
                _ => None,
            }
        }
    };
}

vocabulary!(
    writing_mode_name,
    writing_mode_of,
    WritingMode,
    "horizontal-tb" => WritingMode::HorizontalTb,
    "vertical-rl" => WritingMode::VerticalRl,
);

vocabulary!(
    alignment_name,
    alignment_of,
    Alignment,
    "start" => Alignment::Start,
    "center" => Alignment::Center,
    "end" => Alignment::End,
    "justify" => Alignment::Justify,
);

vocabulary!(
    base_direction_name,
    base_direction_of,
    BaseDirection,
    "auto" => BaseDirection::Auto,
    "left-to-right" => BaseDirection::LeftToRight,
    "right-to-left" => BaseDirection::RightToLeft,
);

/// §3.6's four alignments.
/// Written by hand rather than through the macro above because the fourth carries the character it aligns on, which no closed vocabulary can hold.
fn tab_alignment_name(value: TabAlignment) -> String {
    match value {
        TabAlignment::Start => String::from("start"),
        TabAlignment::Center => String::from("center"),
        TabAlignment::End => String::from("end"),
        TabAlignment::Character(character) => {
            let mut out = String::from("character:");
            quote(&mut out, character.encode_utf8(&mut [0_u8; 4]));
            out
        },
    }
}

fn tab_alignment_of(text: &str) -> Option<TabAlignment> {
    match text {
        "start" => Some(TabAlignment::Start),
        "center" => Some(TabAlignment::Center),
        "end" => Some(TabAlignment::End),
        _ => text.strip_prefix("character:").and_then(|value| {
            let Ok(value) = unquote(value) else {
                return None;
            };
            value.chars().next().map(TabAlignment::Character)
        }),
    }
}

vocabulary!(
    slant_name,
    slant_of,
    FontSlant,
    "normal" => FontSlant::Normal,
    "italic" => FontSlant::Italic,
    "oblique" => FontSlant::Oblique,
);

vocabulary!(
    role_name,
    role_of,
    TextRole,
    "text" => TextRole::Text,
    "plain" => TextRole::Plain,
    "decimal-point" => TextRole::DecimalPoint,
    "digit-group-separator" => TextRole::DigitGroupSeparator,
    "sentence-terminator" => TextRole::SentenceTerminator,
    "sentence-medial" => TextRole::SentenceMedial,
    "grouped-numeral" => TextRole::GroupedNumeral,
    "unit-symbol" => TextRole::UnitSymbol,
    "quantity-symbol" => TextRole::QuantitySymbol,
    "formula" => TextRole::Formula,
    "warichu-bracket" => TextRole::WarichuBracket,
);

vocabulary!(
    frame_name,
    frame_of,
    MetricsFrame,
    "auto" => MetricsFrame::Auto,
    "full-em" => MetricsFrame::FullEm,
    "half-em" => MetricsFrame::HalfEm,
    "proportional" => MetricsFrame::Proportional,
);

vocabulary!(
    ruby_kind_name,
    ruby_kind_of,
    RubyKind,
    "mono" => RubyKind::Mono,
    "group" => RubyKind::Group,
    "jukugo" => RubyKind::Jukugo,
);

vocabulary!(
    script_position_name,
    script_position_of,
    ScriptPosition,
    "superscript" => ScriptPosition::Superscript,
    "subscript" => ScriptPosition::Subscript,
);

/// An OpenType tag as its four characters, for a format a human reads.
fn tag_text(tag: OpenTypeTag) -> String {
    tag.0.iter().map(|byte| char::from(*byte)).collect()
}

mod sha256 {
    use sha2::{Digest as _, Sha256};

    pub(super) fn digest(bytes: &[u8]) -> [u8; 32] {
        Sha256::digest(bytes).into()
    }
}

const fn unknown_format() -> LayoutError {
    LayoutError::invalid_replay("replay.unknown-format", "not a `jlreq.replay/1` bundle")
}

const fn malformed(detail: &'static str) -> LayoutError {
    LayoutError::invalid_replay("replay.malformed-record", detail)
}

const fn unknown_field() -> LayoutError {
    LayoutError::invalid_replay(
        "replay.unknown-field",
        "a record names a field this format version has no meaning for",
    )
}

trait Named: Copy + Eq + 'static {
    const ALL: &'static [Self];

    fn read(name: &str) -> Option<Self>;
    fn name(self) -> &'static str;
}

macro_rules! named {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        enum $name {
            $($variant,)+
        }

        impl Named for $name {
            const ALL: &'static [Self] = &[$(Self::$variant,)+];

            fn read(name: &str) -> Option<Self> {
                Self::ALL
                    .iter()
                    .copied()
                    .find(|value| value.name() == name)
            }

            fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)+
                }
            }
        }
    };
}

named!(RecordKind {
    Text => "text",
    Option => "option",
    Limits => "limits",
    Policy => "policy",
    Feature => "feature",
    Variation => "variation",
    TabStop => "tab-stop",
    Face => "face",
    Block => "block",
    Illustration => "illustration",
    Table=>"table",
    Labels=>"labels",
    Span => "span",
    ParagraphStyle => "paragraph-style",
    ParagraphTabStop => "paragraph-tab-stop",
    ParagraphPolicy => "paragraph-policy",
    Break => "break",
    Construct => "construct",
});
named!(BreakKind {
    Mandatory => "mandatory",
    Discretionary => "discretionary",
    Prohibited => "prohibited",
});
named!(ConstructKind {
    Ruby => "ruby",
    TateChuYoko => "tate-chu-yoko",
    Emphasis => "emphasis",
    Warichu => "warichu",
    Furiwake => "furiwake",
    Jidori => "jidori",
    ReferenceMark => "reference-mark",
    Script => "script",
    Formula => "formula",
});
named!(OptionField {
    Characters => "characters-per-line",
    Lines => "lines-per-column",
    Columns => "columns",
    ColumnGap => "column-gap",
    OrphanLines => "orphan-minimum-lines",
    WidowLines => "widow-minimum-lines",
    ParallelEdge => "parallel-edge",
    ParallelCell => "parallel-cell",
    ParallelCharacters => "parallel-characters",
    ParallelLineGap => "parallel-line-gap",
    ParallelNoteGap => "parallel-note-gap",
    ParallelClearance => "parallel-clearance",
    ParallelAdjustment => "parallel-adjustment",
    LineExtent => "line-extent",
    FontSize => "font-size",
    WritingMode => "writing-mode",
    Alignment => "alignment",
    BaseDirection => "base-direction",
    LineGap => "line-gap",
    TabWidth => "tab-width",
    FirstLineIndent => "first-line-indent",
    Widow => "widow",
    RubyInline => "ruby-inline",
    RubyBlock => "ruby-block",
    Language => "language",
});
named!(LimitField {
    InputBytes => "input-bytes",
    Fonts => "fonts",
    FontBytes => "font-bytes",
    Paragraphs => "paragraphs",
    Runs => "runs",
    Glyphs => "glyphs",
    Constructs => "constructs",
    CoreOperations => "core-operations",
});
named!(TabStopField {
    Position => "position",
    Alignment => "alignment",
});
named!(FaceField {
    Family => "family",
    Weight => "weight",
    Width => "width",
    Slant => "slant",
    Index => "index",
    Bytes => "bytes",
    Sha256 => "sha256",
    Primary => "primary",
    Fallback => "fallback",
    Variations => "variations",
    Embolden => "embolden",
    Skew => "skew",
});
named!(LabelField {
    Size=>"font-size",
    Odd=>"odd-head",
    Even=>"even-head",
    HeadPosition=>"head-position",
    NumberPosition=>"number-position",
    Numbers=>"numbers",
    PairSpacing=>"pair-spacing",
    NumberClearance=>"number-clearance",
    OmitHeadsOn=>"omit-heads-on",
    OmitNumbersOn=>"omit-numbers-on",
    BottomCenterNumbersOn=>"bottom-center-numbers-on",
    Inset=>"inset",
    Gap=>"gap",
});

named!(TableField {
    Id=>"id",
    Target=>"target",
    Offset=>"offset",
    Inline=>"inline",
    Rows=>"rows",
    Header=>"header",
    Caption=>"caption",
    Gap=>"gap",
    Repeat=>"repeat-header",
    Rules=>"split-rule",
});
named!(ImageField {
    Id => "id",
    Target => "target",
    Offset => "offset",
    Inline => "inline",
    Block => "block",
    Side => "side",
    Gap => "gap",
    Cells => "minimum-cells",
    Inside => "inside-weight",
    Outside => "outside-weight",
});
named!(BlockField {
    Heading => "heading",
    Gap => "gap",
    Indent => "indent",
    LineGap => "line-gap",
    Compact => "compact-foot",
    Target => "footnote-of",
    Sidenote => "sidenote-of",
    Parallel => "parallel-of",
    Endnote => "endnote-of",
    FirstLine => "first-line-characters",
    Continuation => "continuation-indent",
    Offset => "offset",
    Span => "line-span",
    Columns => "column-span",
    FirstColumn => "first-column",
    Start => "break-before",
    Even => "even-page-end",
    Range => "range",
    Id => "id",
});
named!(SpanField {
    Families => "families",
    Weight => "weight",
    Width => "width",
    Slant => "slant",
    Size => "size",
    Language => "language",
    Role => "role",
    Frame => "frame",
    InlineScale => "inline-scale",
    BlockScale => "block-scale",
    Features => "features",
    Variations => "variations",
});
named!(ParagraphField {
    LineExtent => "line-extent",
    Alignment => "alignment",
    FirstLineIndent => "first-line-indent",
    Widow => "widow",
    TabStops => "tab-stops",
});
named!(RubyField {
    Kind => "kind",
    Base => "base",
    Annotation => "annotation",
    InlineScale => "inline-scale",
    BlockScale => "block-scale",
    Runs => "runs",
});
named!(RangeField { Range => "range" });
named!(MarkField {
    Range => "range",
    Mark => "mark",
});
named!(FuriwakeField {
    Range => "range",
    Columns => "columns",
    LineGap => "line-gap",
});
named!(JidoriField {
    Range => "range",
    Cells => "cells",
});
named!(ScriptField {
    Range => "range",
    Annotation => "annotation",
    Position => "position",
});

struct Field<'a, K> {
    key: K,
    value: String,
    raw: &'a str,
}

struct Fields<'a, K> {
    values: Vec<Field<'a, K>>,
}

impl<'a, K: Named> Fields<'a, K> {
    fn read(rest: &'a str) -> Result<Self, LayoutError> {
        let mut values: Vec<Field<'a, K>> = Vec::new();
        for token in tokens(rest) {
            let field = field_of(token)?;
            if values.iter().any(|held| held.key == field.key) {
                return Err(malformed("a record states a field more than once"));
            }
            values.push(field);
        }
        Ok(Self { values })
    }

    fn get(&self, key: K) -> Option<&str> {
        self.values
            .iter()
            .find(|field| field.key == key)
            .map(|field| field.value.as_str())
    }
}

impl<'a, K> IntoIterator for Fields<'a, K> {
    type Item = Field<'a, K>;
    type IntoIter = std::vec::IntoIter<Field<'a, K>>;

    fn into_iter(self) -> Self::IntoIter {
        self.values.into_iter()
    }
}

impl<'fields, 'input, K> IntoIterator for &'fields Fields<'input, K> {
    type Item = &'fields Field<'input, K>;
    type IntoIter = core::slice::Iter<'fields, Field<'input, K>>;

    fn into_iter(self) -> Self::IntoIter {
        self.values.iter()
    }
}

struct Once<T> {
    value: Option<T>,
}

impl<T> Once<T> {
    const fn empty() -> Self {
        Self { value: None }
    }

    fn set(&mut self, value: T, duplicate: LayoutError) -> Result<(), LayoutError> {
        if self.value.is_some() {
            return Err(duplicate);
        }
        self.value = Some(value);
        Ok(())
    }

    fn required(self, missing: LayoutError) -> Result<T, LayoutError> {
        self.value.ok_or(missing)
    }

    fn optional(self) -> Option<T> {
        self.value
    }
}

struct ParagraphGroup {
    style: Once<ParagraphStyle>,
    stops: ParagraphStops,
    policy: Option<jlreq_core::StyleBuilder>,
}

enum ParagraphStops {
    None,
    Some { first: TabStop, rest: Vec<TabStop> },
}

impl ParagraphStops {
    const fn new() -> Self {
        Self::None
    }

    fn push(&mut self, stop: TabStop) {
        match self {
            Self::None => {
                *self = Self::Some {
                    first: stop,
                    rest: Vec::new(),
                };
            },
            Self::Some { rest, .. } => rest.push(stop),
        }
    }

    fn add_to(self, stops: &mut Option<Vec<TabStop>>) {
        match self {
            Self::None => {},
            Self::Some { first, rest } => {
                let held = stops.get_or_insert_with(Vec::new);
                held.push(first);
                held.extend(rest);
            },
        }
    }
}

impl ParagraphGroup {
    const fn new() -> Self {
        Self {
            style: Once::empty(),
            stops: ParagraphStops::new(),
            policy: None,
        }
    }

    fn answer(&mut self, question: &str, answer: &str) -> Result<(), LayoutError> {
        let builder = self
            .policy
            .take()
            .unwrap_or_else(jlreq_core::Style::builder);
        self.policy = Some(
            builder
                .answer(question, answer)
                .map_err(LayoutError::from)?,
        );
        Ok(())
    }

    fn finish(self) -> Result<ParagraphStyle, LayoutError> {
        let mut style = self.style.required(malformed(
            "a paragraph child record names no stated paragraph style",
        ))?;
        self.stops.add_to(&mut style.tab_stops);
        if let Some(builder) = self.policy {
            style.style = Some(builder.build().map_err(LayoutError::from)?);
        }
        Ok(style)
    }
}

struct ParagraphGroups {
    values: std::collections::BTreeMap<(usize, usize), ParagraphGroup>,
}

impl ParagraphGroups {
    const fn new() -> Self {
        Self {
            values: std::collections::BTreeMap::new(),
        }
    }

    fn get_mut(&mut self, range: core::ops::Range<usize>) -> &mut ParagraphGroup {
        self.values
            .entry((range.start, range.end))
            .or_insert_with(ParagraphGroup::new)
    }

    fn add_to(self, builder: &mut DocumentBuilder) -> Result<(), LayoutError> {
        for ((start, end), group) in self.values {
            builder.paragraph_style(start..end, group.finish()?)?;
        }
        Ok(())
    }
}

/// What a bundle's records build, in the order they arrive.
struct Reader {
    document_format: bool,
    text: Once<String>,
    options: Once<LayoutOptions>,
    limits: Once<ResourceLimits>,
    labels: Once<crate::PageLabels>,
    faces: Vec<Face>,
    spans: Vec<(core::ops::Range<usize>, SpanStyle)>,
    blocks: Vec<crate::DocumentBlock>,
    images: Vec<crate::document::Anchored<crate::Illustration>>,
    tables: Vec<crate::document::Anchored<crate::Table>>,
    paragraphs: ParagraphGroups,
    breaks: Vec<(BreakKind, usize)>,
    constructs: Vec<DocumentConstruct>,
    features: Vec<OpenTypeFeature>,
    variations: Vec<FontVariation>,
    stops: Vec<TabStop>,
    policy: jlreq_core::StyleBuilder,
}

impl Reader {
    const fn new() -> Self {
        Self {
            document_format: false,
            text: Once::empty(),
            options: Once::empty(),
            limits: Once::empty(),
            labels: Once::empty(),
            faces: Vec::new(),
            spans: Vec::new(),
            blocks: Vec::new(),
            images: Vec::new(),
            tables: Vec::new(),
            paragraphs: ParagraphGroups::new(),
            breaks: Vec::new(),
            constructs: Vec::new(),
            features: Vec::new(),
            variations: Vec::new(),
            stops: Vec::new(),
            policy: jlreq_core::Style::builder(),
        }
    }

    fn record(&mut self, line: &str) -> Result<(), LayoutError> {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            return Ok(());
        }
        let (keyword, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let kind = RecordKind::read(keyword)
            .ok_or_else(|| malformed("a record begins with an unknown keyword"))?;
        match kind {
            RecordKind::Text => self.read_text(rest),
            RecordKind::Option => self.read_option(rest),
            RecordKind::Limits => self.read_limits(rest),
            RecordKind::Policy => self.read_policy(rest),
            RecordKind::Feature => self.read_feature(rest),
            RecordKind::Variation => self.read_variation(rest),
            RecordKind::TabStop => self.read_tab_stop(rest),
            RecordKind::Face => self.read_face(rest),
            RecordKind::Block => self.read_block(rest),
            RecordKind::Labels => {
                if !self.document_format {
                    return Err(unknown_field());
                }
                self.labels.set(
                    read_labels(rest)?,
                    malformed("a bundle states its page labels more than once"),
                )
            },
            RecordKind::Table => {
                if !self.document_format {
                    return Err(unknown_field());
                }
                self.tables.push(read_table(rest)?);
                Ok(())
            },
            RecordKind::Illustration => {
                if !self.document_format {
                    return Err(unknown_field());
                }
                self.images.push(read_image(rest)?);
                Ok(())
            },
            RecordKind::Span => self.read_span(rest),
            RecordKind::ParagraphStyle => self.read_paragraph_style(rest),
            RecordKind::ParagraphTabStop => self.read_paragraph_tab_stop(rest),
            RecordKind::ParagraphPolicy => self.read_paragraph_policy(rest),
            RecordKind::Break => self.read_break(rest),
            RecordKind::Construct => self.read_construct(rest),
        }
    }

    fn read_text(&mut self, rest: &str) -> Result<(), LayoutError> {
        self.text.set(
            unquote(rest.trim())?,
            malformed("a bundle states its text more than once"),
        )
    }

    fn dimensions(&self, fields: &Fields<'_, OptionField>) -> Result<LayoutOptions, LayoutError> {
        let page = [
            OptionField::Characters,
            OptionField::Lines,
            OptionField::Columns,
            OptionField::ColumnGap,
        ]
        .map(|key| fields.get(key));
        let has_page = page.iter().any(Option::is_some)
            || fields.get(OptionField::OrphanLines).is_some()
            || fields.get(OptionField::WidowLines).is_some()
            || parallel::present(fields);
        if has_page && !self.document_format {
            return Err(unknown_field());
        }
        let size = fields
            .get(OptionField::FontSize)
            .ok_or_else(|| malformed("an option record needs a font size"))?;
        let em = FontSize(positive_units(size, OptionKind::FontSize)?);
        let line_gap = fields
            .get(OptionField::LineGap)
            .map(|value| non_negative_units(value, OptionKind::LineGap))
            .transpose()?
            .unwrap_or_default();
        if let Some(extent) = fields.get(OptionField::LineExtent) {
            if has_page {
                return Err(malformed("a page grid already determines the line extent"));
            }
            let extent = LineExtent(positive_units(extent, OptionKind::LineExtent)?);
            let mut options = LayoutOptions::new(extent, em);
            options.line_gap = line_gap;
            return Ok(options);
        }
        let [Some(chars), Some(lines), Some(columns), Some(gap)] = page else {
            return Err(malformed(
                "an option record needs a line extent or a complete page grid",
            ));
        };
        let counts = GridCounts {
            characters_per_line: number(chars)?,
            lines_per_column: number(lines)?,
            columns: number(columns)?,
        };
        let grid = PageFormat::try_new(em, counts)?.gaps(
            crate::units::block_extent(line_gap),
            crate::units::inline_extent(non_negative_units(gap, OptionKind::ColumnGap)?),
        )?;
        let grid = parallel::read(fields, grid)?;
        let minimum = |key| {
            fields
                .get(key)
                .map_or(Ok(std::num::NonZeroU16::MIN), number)
        };
        Ok(LayoutOptions::for_pages(
            grid.with_orphan(minimum(OptionField::OrphanLines)?)
                .with_widow(minimum(OptionField::WidowLines)?),
        ))
    }

    fn read_option(&mut self, rest: &str) -> Result<(), LayoutError> {
        let fields = fields_of::<OptionField>(rest)?;
        let mut options = self.dimensions(&fields)?;
        for field in &fields {
            match field.key {
                OptionField::WritingMode => {
                    options.writing_mode =
                        writing_mode_of(&field.value).ok_or_else(unknown_field)?;
                },
                OptionField::Alignment => {
                    options.alignment = alignment_of(&field.value).ok_or_else(unknown_field)?;
                },
                OptionField::BaseDirection => {
                    options.base_direction =
                        base_direction_of(&field.value).ok_or_else(unknown_field)?;
                },
                OptionField::LineExtent
                | OptionField::FontSize
                | OptionField::LineGap
                | OptionField::Characters
                | OptionField::Lines
                | OptionField::Columns
                | OptionField::ColumnGap
                | OptionField::OrphanLines
                | OptionField::WidowLines
                | OptionField::ParallelEdge
                | OptionField::ParallelCell
                | OptionField::ParallelCharacters
                | OptionField::ParallelLineGap
                | OptionField::ParallelNoteGap
                | OptionField::ParallelClearance
                | OptionField::ParallelAdjustment => {},
                OptionField::TabWidth => options.tab_width = number(&field.value)?,
                OptionField::FirstLineIndent => {
                    options.first_line_indent =
                        non_negative_units(&field.value, OptionKind::FirstLineIndent)?;
                },
                OptionField::Widow => options.widow = widow_of(&field.value)?,
                OptionField::RubyInline => {
                    options.ruby_scale.inline = EmFraction::new(number(&field.value)?);
                },
                OptionField::RubyBlock => {
                    options.ruby_scale.block = EmFraction::new(number(&field.value)?);
                },
                OptionField::Language => field.value.clone_into(&mut options.language),
            }
        }
        options.check_parallel_area()?;
        self.options.set(
            options,
            malformed("a bundle states its options more than once"),
        )
    }

    fn read_limits(&mut self, rest: &str) -> Result<(), LayoutError> {
        let mut limits = ResourceLimits::default();
        for field in fields_of::<LimitField>(rest)? {
            let value = number::<usize>(&field.value)?;
            match field.key {
                LimitField::InputBytes => limits.input_bytes = value,
                LimitField::Fonts => limits.fonts = value,
                LimitField::FontBytes => limits.font_bytes = value,
                LimitField::Paragraphs => limits.paragraphs = value,
                LimitField::Runs => limits.runs = value,
                LimitField::Glyphs => limits.glyphs = value,
                LimitField::Constructs => limits.constructs = value,
                LimitField::CoreOperations => limits.core_operations = value,
            }
        }
        self.limits.set(
            limits,
            malformed("a bundle states its limits more than once"),
        )
    }

    fn read_policy(&mut self, rest: &str) -> Result<(), LayoutError> {
        let (question, answer) = rest
            .trim()
            .split_once('=')
            .ok_or_else(|| malformed("a `policy` record is not `question=answer`"))?;
        self.policy = core::mem::replace(&mut self.policy, jlreq_core::Style::builder())
            .answer(question.trim(), answer.trim())
            .map_err(LayoutError::from)?;
        Ok(())
    }

    fn read_feature(&mut self, rest: &str) -> Result<(), LayoutError> {
        self.features.push(feature_of(rest.trim())?);
        Ok(())
    }

    fn read_variation(&mut self, rest: &str) -> Result<(), LayoutError> {
        self.variations.push(variation_of(rest.trim())?);
        Ok(())
    }

    fn read_tab_stop(&mut self, rest: &str) -> Result<(), LayoutError> {
        let fields = fields_of::<TabStopField>(rest)?;
        let position = fields
            .get(TabStopField::Position)
            .ok_or_else(|| malformed("a `tab-stop` record states no position"))?;
        let alignment = fields
            .get(TabStopField::Alignment)
            .ok_or_else(|| malformed("a `tab-stop` record states no alignment"))?;
        self.stops.push(TabStop {
            position: positive_units(position, OptionKind::TabStop)?,
            alignment: tab_alignment_of(alignment).ok_or_else(unknown_field)?,
        });
        Ok(())
    }

    fn read_face(&mut self, rest: &str) -> Result<(), LayoutError> {
        let fields = fields_of::<FaceField>(rest)?;
        let mut face = Face {
            family: String::new(),
            style: FontStyle::NORMAL,
            index: 0,
            bytes: 0,
            digest: [0_u8; 32],
            selection: FaceSelection {
                primary: self.faces.is_empty(),
                fallback: self.faces.len(),
            },
            default_variations: Vec::new(),
            synthesis: FontSynthesis::default(),
        };
        let (mut weight, mut width, mut slant) = (NORMAL_WEIGHT, NORMAL_WIDTH, FontSlant::Normal);
        let (mut embolden, mut skew) = (false, 0_i32);
        for field in &fields {
            match field.key {
                FaceField::Family => field.value.clone_into(&mut face.family),
                FaceField::Weight => weight = number(&field.value)?,
                FaceField::Width => width = number(&field.value)?,
                FaceField::Slant => slant = slant_of(&field.value).ok_or_else(unknown_field)?,
                FaceField::Index => face.index = number(&field.value)?,
                FaceField::Bytes => face.bytes = number(&field.value)?,
                FaceField::Sha256 => face.digest = digest_of(&field.value)?,
                FaceField::Primary => face.selection.primary = number(&field.value)?,
                FaceField::Fallback => face.selection.fallback = number(&field.value)?,
                FaceField::Embolden => embolden = number(&field.value)?,
                FaceField::Skew => skew = number(&field.value)?,
                FaceField::Variations => {
                    face.default_variations = face_variations(&field.value)?;
                },
            }
        }
        face.style = FontStyle::new(weight, width, slant);
        face.synthesis = FontSynthesis::try_new(embolden, Some(to_f32(skew)))?;
        self.faces.push(face);
        Ok(())
    }

    fn read_block(&mut self, rest: &str) -> Result<(), LayoutError> {
        if !self.document_format {
            return Err(unknown_field());
        }
        let fields = fields_of::<BlockField>(rest)?;
        let range = fields
            .get(BlockField::Range)
            .ok_or_else(|| malformed("a block needs a source range"))
            .and_then(range_of)?;
        let id = fields
            .get(BlockField::Id)
            .ok_or_else(|| malformed("a block needs a name"))?;
        self.blocks.push(crate::DocumentBlock {
            id: id.to_owned(),
            range,
            role: read_role(&fields)?,
        });
        Ok(())
    }

    fn read_span(&mut self, rest: &str) -> Result<(), LayoutError> {
        let (range, rest) = leading_range(rest)?;
        let mut style = SpanStyle::plain();
        let (mut weight, mut width, mut slant) = (NORMAL_WEIGHT, NORMAL_WIDTH, FontSlant::Normal);
        for field in fields_of::<SpanField>(rest)? {
            match field.key {
                SpanField::Families => style.families = string_list(field.raw)?,
                SpanField::Weight => weight = number(&field.value)?,
                SpanField::Width => width = number(&field.value)?,
                SpanField::Slant => slant = slant_of(&field.value).ok_or_else(unknown_field)?,
                SpanField::Size => {
                    style.font_size = Some(positive_units(&field.value, OptionKind::FontSize)?);
                },
                SpanField::Language => style.language = Some(field.value),
                SpanField::Role => style.role = role_of(&field.value).ok_or_else(unknown_field)?,
                SpanField::Frame => {
                    style.frame = frame_of(&field.value).ok_or_else(unknown_field)?;
                },
                SpanField::InlineScale => {
                    style.scale.inline = EmFraction::new(number(&field.value)?);
                },
                SpanField::BlockScale => {
                    style.scale.block = EmFraction::new(number(&field.value)?);
                },
                SpanField::Features => style.features = feature_list(&field.value)?,
                SpanField::Variations => style.variations = variation_list(&field.value)?,
            }
        }
        style.font_style = FontStyle::new(weight, width, slant);
        self.spans.push((range, style));
        Ok(())
    }

    fn read_paragraph_style(&mut self, rest: &str) -> Result<(), LayoutError> {
        let (range, rest) = leading_range(rest)?;
        let mut style = ParagraphStyle::new();
        for field in fields_of::<ParagraphField>(rest)? {
            match field.key {
                ParagraphField::LineExtent => {
                    style.line_extent = Some(positive_units(&field.value, OptionKind::LineExtent)?);
                },
                ParagraphField::Alignment => {
                    style.alignment = Some(alignment_of(&field.value).ok_or_else(unknown_field)?);
                },
                ParagraphField::FirstLineIndent => {
                    style.first_line_indent = Some(non_negative_units(
                        &field.value,
                        OptionKind::FirstLineIndent,
                    )?);
                },
                ParagraphField::Widow => style.widow = Some(widow_of(&field.value)?),
                ParagraphField::TabStops if field.value == "stated" => {
                    style.tab_stops = Some(Vec::new());
                },
                ParagraphField::TabStops => return Err(unknown_field()),
            }
        }
        self.paragraphs.get_mut(range).style.set(
            style,
            malformed("a bundle states a paragraph style more than once"),
        )
    }

    fn read_paragraph_tab_stop(&mut self, rest: &str) -> Result<(), LayoutError> {
        let (range, rest) = leading_range(rest)?;
        let fields = fields_of::<TabStopField>(rest)?;
        let stop = TabStop {
            position: positive_units(
                fields
                    .get(TabStopField::Position)
                    .ok_or_else(|| malformed("a paragraph tab stop states no position"))?,
                OptionKind::TabStop,
            )?,
            alignment: fields
                .get(TabStopField::Alignment)
                .and_then(tab_alignment_of)
                .ok_or_else(|| malformed("a paragraph tab stop states no alignment"))?,
        };
        self.paragraphs.get_mut(range).stops.push(stop);
        Ok(())
    }

    fn read_paragraph_policy(&mut self, rest: &str) -> Result<(), LayoutError> {
        let (range, rest) = leading_range(rest)?;
        let (question, answer) = rest
            .trim()
            .split_once('=')
            .ok_or_else(|| malformed("a `paragraph-policy` record is not `question=answer`"))?;
        self.paragraphs
            .get_mut(range)
            .answer(question.trim(), answer.trim())
    }

    fn read_break(&mut self, rest: &str) -> Result<(), LayoutError> {
        let (kind, offset) = rest
            .trim()
            .split_once(char::is_whitespace)
            .ok_or_else(|| malformed("a `break` record is not `kind offset`"))?;
        let kind = BreakKind::read(kind)
            .ok_or_else(|| malformed("a `break` record names an unknown kind"))?;
        self.breaks.push((kind, number(offset.trim())?));
        Ok(())
    }

    fn read_construct(&mut self, rest: &str) -> Result<(), LayoutError> {
        let (kind, rest) = rest
            .trim()
            .split_once(char::is_whitespace)
            .ok_or_else(|| malformed("a `construct` record states no kind"))?;
        let kind = ConstructKind::read(kind)
            .ok_or_else(|| malformed("a `construct` record names an unknown kind"))?;
        let construct =
            match kind {
                ConstructKind::Ruby => read_ruby_construct(rest)?,
                ConstructKind::TateChuYoko => {
                    let fields = fields_of::<RangeField>(rest)?;
                    DocumentConstruct::TateChuYoko(required_range(&fields, RangeField::Range)?)
                },
                ConstructKind::Emphasis => {
                    let fields = fields_of::<MarkField>(rest)?;
                    DocumentConstruct::Emphasis {
                        range: required_range(&fields, MarkField::Range)?,
                        mark: fields
                            .get(MarkField::Mark)
                            .and_then(|value| value.chars().next())
                            .ok_or_else(|| malformed("an emphasis construct states no mark"))?,
                    }
                },
                ConstructKind::Warichu => {
                    let fields = fields_of::<RangeField>(rest)?;
                    DocumentConstruct::Warichu(required_range(&fields, RangeField::Range)?)
                },
                ConstructKind::Furiwake => read_furiwake_construct(rest)?,
                ConstructKind::Jidori => {
                    let fields = fields_of::<JidoriField>(rest)?;
                    DocumentConstruct::Jidori {
                        range: required_range(&fields, JidoriField::Range)?,
                        cells: number(fields.get(JidoriField::Cells).ok_or_else(|| {
                            malformed("a jidori construct states no cell count")
                        })?)?,
                    }
                },
                ConstructKind::ReferenceMark => {
                    let fields = fields_of::<MarkField>(rest)?;
                    DocumentConstruct::ReferenceMark {
                        range: required_range(&fields, MarkField::Range)?,
                        mark: fields
                            .get(MarkField::Mark)
                            .ok_or_else(|| malformed("a reference mark states no mark"))?
                            .to_owned(),
                    }
                },
                ConstructKind::Script => {
                    let fields = fields_of::<ScriptField>(rest)?;
                    DocumentConstruct::Script {
                        range: required_range(&fields, ScriptField::Range)?,
                        annotation: fields
                            .get(ScriptField::Annotation)
                            .ok_or_else(|| malformed("a script construct states no annotation"))?
                            .to_owned(),
                        position: fields
                            .get(ScriptField::Position)
                            .and_then(script_position_of)
                            .ok_or_else(|| malformed("a script construct states no position"))?,
                    }
                },
                ConstructKind::Formula => {
                    let fields = fields_of::<RangeField>(rest)?;
                    DocumentConstruct::Formula(required_range(&fields, RangeField::Range)?)
                },
            };
        self.constructs.push(construct);
        Ok(())
    }

    fn finish(self) -> Result<Bundle, LayoutError> {
        validate_face_selections(&self.faces)?;
        let text = self.text.required(malformed("a bundle states no text"))?;
        let mut options = self
            .options
            .required(malformed("a bundle states no options"))?;
        if let Some(limits) = self.limits.optional() {
            options.limits = limits;
        }
        options.features = self.features;
        options.variations = self.variations;
        options.tab_stops = self.stops;
        options.style = self.policy.build().map_err(LayoutError::from)?;

        let mut builder = DocumentBuilder::new(text);
        if let Some(labels) = self.labels.optional() {
            builder.page_labels(labels);
        }
        for block in self.blocks {
            builder.block(block)?;
        }
        for table in self.tables {
            builder.table(table.id, table.anchor, table.item)?;
        }
        for image in self.images {
            builder.illustration(image.id, image.anchor, image.item)?;
        }
        for (range, style) in self.spans {
            builder.span(range, style)?;
        }

        for (kind, offset) in self.breaks {
            match kind {
                BreakKind::Mandatory => builder.mandatory_break(offset)?,
                BreakKind::Discretionary => builder.discretionary_break(offset)?,
                BreakKind::Prohibited => builder.prohibit_break(offset)?,
            };
        }
        self.paragraphs.add_to(&mut builder)?;
        for construct in self.constructs {
            add_construct(&mut builder, construct)?;
        }
        Ok(Bundle {
            document: builder.build()?,
            options,
            faces: self.faces,
        })
    }
}

fn read_label_edge(value: &str) -> Result<crate::LabelPosition, LayoutError> {
    use crate::LabelPosition::{BottomCenter, BottomOuter, ForeEdge, TopCenter, TopOuter};
    [TopOuter, BottomOuter, TopCenter, BottomCenter, ForeEdge]
        .into_iter()
        .find(|p| p.name() == value)
        .ok_or_else(unknown_field)
}

fn read_labels(rest: &str) -> Result<crate::PageLabels, LayoutError> {
    let fields = fields_of::<LabelField>(rest)?;
    let size = fields
        .get(LabelField::Size)
        .ok_or_else(|| malformed("page labels need a font size"))?;
    let labels = crate::PageLabels::new(FontSize(positive_units(size, OptionKind::FontSize)?));
    let mut labels = match (fields.get(LabelField::Odd), fields.get(LabelField::Even)) {
        (Some(odd), other) => labels.with_running_heads(odd, other)?,
        (None, None) => labels,
        (None, Some(_)) => return Err(malformed("a double running head needs both titles")),
    };
    let pages = |list: &str| {
        list.split(',')
            .map(number::<usize>)
            .collect::<Result<Vec<_>, _>>()
    };
    if let Some(field) = fields.get(LabelField::OmitHeadsOn) {
        labels = labels.omit_running_heads_on(&pages(field)?)?;
    }
    if let Some(field) = fields.get(LabelField::OmitNumbersOn) {
        labels = labels.omit_page_numbers_on(&pages(field)?)?;
    }
    if let Some(field) = fields.get(LabelField::BottomCenterNumbersOn) {
        labels = labels.with_bottom_center_numbers_on(&pages(field)?)?;
    }
    if let Some(head) = fields.get(LabelField::HeadPosition) {
        labels.positions.0 = read_label_edge(head)?;
    }
    if let Some(number) = fields.get(LabelField::NumberPosition) {
        labels.positions.1 = read_label_edge(number)?;
    }
    labels.show_numbers = match fields.get(LabelField::Numbers) {
        None | Some("show") => true,
        Some("hide") => false,
        _ => return Err(unknown_field()),
    };
    labels.allow_adjacent = match fields.get(LabelField::NumberClearance) {
        None | Some("adjacent") => false,
        Some("overlap") => true,
        _ => return Err(unknown_field()),
    };
    labels.narrow = match fields.get(LabelField::PairSpacing) {
        None | Some("double") => false,
        Some("one-and-half") => true,
        _ => return Err(unknown_field()),
    };
    labels.inset = match fields.get(LabelField::Inset) {
        None => crate::pages::LabelInset::Automatic,
        Some("one-em") => crate::pages::LabelInset::OneEm,
        Some("flush") => crate::pages::LabelInset::Flush,
        _ => return Err(unknown_field()),
    };
    labels.gap = fields
        .get(LabelField::Gap)
        .map(|v| non_negative_units(v, OptionKind::LabelGap).map(crate::units::block_extent))
        .transpose()?;
    Ok(labels)
}

fn read_table(rest: &str) -> Result<crate::document::Anchored<crate::Table>, LayoutError> {
    use TableField as Key;
    let fields = fields_of::<Key>(rest)?;
    let get = |key| {
        fields
            .get(key)
            .ok_or_else(|| malformed("a table field is missing"))
    };
    let target = crate::Anchor::new(get(Key::Target)?, number(get(Key::Offset)?)?);
    let rows = |text: &str, kind| {
        text.split(',')
            .map(|v| positive_units(v, kind).map(Positive26_6::block_extent))
            .collect::<Result<Vec<_>, _>>()
    };
    let mut item = crate::Table::from_dimensions(
        positive_units(get(Key::Inline)?, OptionKind::TableInline)?.inline_extent(),
        rows(get(Key::Rows)?, OptionKind::TableRows)?,
    )?;
    if let Some(v) = fields.get(Key::Header) {
        item.header = rows(v, OptionKind::TableHeader)?;
    }
    if let Some(v) = fields.get(Key::Caption) {
        item.caption = rows(v, OptionKind::TableCaption)?;
    }
    if let Some(v) = fields.get(Key::Gap) {
        item.gap = Some(crate::units::block_extent(non_negative_units(
            v,
            OptionKind::TableGap,
        )?));
    }
    item.repeat = match fields.get(Key::Repeat) {
        None | Some("page") => false,
        Some("every") => true,
        _ => return Err(unknown_field()),
    };
    item.both = match fields.get(Key::Rules) {
        None | Some("continuation") => false,
        Some("both") => true,
        _ => return Err(unknown_field()),
    };
    Ok(crate::document::Anchored {
        id: get(Key::Id)?.to_owned(),
        anchor: target,
        item,
    })
}

fn read_image(rest: &str) -> Result<crate::document::Anchored<crate::Illustration>, LayoutError> {
    use ImageField as Key;
    let fields = fields_of::<Key>(rest)?;
    let get = |key| {
        fields
            .get(key)
            .ok_or_else(|| malformed("an illustration field is missing"))
    };
    let target = crate::Anchor::new(get(Key::Target)?, number(get(Key::Offset)?)?);
    let image = crate::Illustration::from_dimensions(
        positive_units(get(Key::Inline)?, OptionKind::IllustrationInline)?,
        positive_units(get(Key::Block)?, OptionKind::IllustrationBlock)?,
    )?;
    let clearance = match (fields.get(Key::Gap), fields.get(Key::Cells)) {
        (None, None) => None,
        (Some(gap), Some(count)) => Some((
            crate::units::inline_extent(non_negative_units(gap, OptionKind::IllustrationGap)?),
            number(count)?,
        )),
        _ => {
            return Err(malformed(
                "a clearance needs a gap and a minimum cell count",
            ));
        },
    };
    Ok(crate::document::Anchored {
        id: get(Key::Id)?.to_owned(),
        anchor: target,
        item: match (
            fields.get(Key::Side),
            fields.get(Key::Inside),
            fields.get(Key::Outside),
        ) {
            (Some("inline-start"), None, None) => {
                image.wrapped(crate::IllustrationSide::InlineStart, clearance)?
            },
            (Some("inline-end"), None, None) => {
                image.wrapped(crate::IllustrationSide::InlineEnd, clearance)?
            },
            (None, Some(inside), Some(outside)) if clearance.is_none() => {
                image.with_weight(number(inside)?, number(outside)?)?
            },
            _ => return Err(unknown_field()),
        },
    })
}

fn read_endnote(
    fields: &Fields<'_, BlockField>,
    target: &str,
) -> Result<crate::document::BlockRole, LayoutError> {
    use BlockField as Key;
    if read_heading(fields)?.is_some()
        || [
            Key::Heading,
            Key::Sidenote,
            Key::Parallel,
            Key::Target,
            Key::Gap,
            Key::Indent,
            Key::Compact,
        ]
        .into_iter()
        .any(|key| fields.get(key).is_some())
    {
        return Err(malformed(
            "an endnote cannot also be a heading or another kind of note",
        ));
    }
    let byte = fields
        .get(Key::Offset)
        .ok_or_else(|| malformed("an endnote requires an offset"))?;
    let mut note = crate::Endnote::new(crate::Anchor::new(target, number(byte)?));
    if let Some(n) = fields.get(Key::FirstLine) {
        note = note.with_first_line_characters(number(n)?)?;
    }
    match fields.get(Key::Continuation) {
        None | Some("2") => {},
        Some("1") => note = note.with_single_cell_indent(),
        _ => {
            return Err(malformed(
                "an endnote continuation indent must be one or two cells",
            ));
        },
    }
    if let Some(n) = fields.get(Key::LineGap) {
        note = note.gap(crate::units::block_extent(number(n)?))?;
    }
    Ok(crate::document::BlockRole::Endnote(note))
}

fn read_role(fields: &Fields<'_, BlockField>) -> Result<crate::document::BlockRole, LayoutError> {
    use crate::document::BlockRole;
    if let Some(target) = fields.get(BlockField::Endnote) {
        return read_endnote(fields, target);
    }
    if fields.get(BlockField::FirstLine).is_some() || fields.get(BlockField::Continuation).is_some()
    {
        return Err(malformed(
            "endnote line lengths and indents require a target",
        ));
    }
    match (
        read_heading(fields)?,
        read_inline_heading(fields)?,
        fields.get(BlockField::Target),
        fields.get(BlockField::Sidenote),
        fields.get(BlockField::Parallel),
        fields.get(BlockField::Offset),
    ) {
        (None, None, None, None, None, None) => Ok(BlockRole::Body),
        (Some(title), None, None, None, None, None) => Ok(title),
        (None, Some(title), None, None, None, None) => Ok(BlockRole::Inline(title)),
        (None, None, None, None, Some(target), Some(offset)) => Ok(BlockRole::Parallel(
            crate::Anchor::new(target, number(offset)?),
        )),
        (None, None, None, Some(target), None, Some(offset)) => Ok(BlockRole::Sidenote(
            crate::Anchor::new(target, number(offset)?),
        )),
        (None, None, Some(target), None, None, Some(offset)) => Ok(BlockRole::Footnote(
            crate::Anchor::new(target, number(offset)?),
        )),
        _ => Err(malformed(
            "expected a single heading style or one note target with an offset",
        )),
    }
}

fn read_inline_heading(
    fields: &Fields<'_, BlockField>,
) -> Result<Option<crate::InlineHeading>, LayoutError> {
    use crate::units::{block_extent, inline_extent};
    let gap = fields.get(BlockField::Gap);
    let indent = fields.get(BlockField::Indent);
    let line_gap = fields.get(BlockField::LineGap);
    let compact = fields.get(BlockField::Compact);
    let mut title = match fields.get(BlockField::Heading) {
        None if [gap, indent, line_gap, compact].iter().all(Option::is_none) => return Ok(None),
        Some("run-in") if compact.is_none() => crate::InlineHeading::run_in(),
        Some("cut-in") => crate::InlineHeading::cut_in(),
        _ => {
            return Err(malformed(
                "expected a run-in or cut-in heading and matching fields",
            ));
        },
    };
    if let Some(width) = gap {
        title = title.with_gap(inline_extent(number(width)?))?;
    }
    match (indent, line_gap) {
        (None, None) => {},
        (Some(x), Some(y)) => {
            title =
                title.with_cut_in_spacing(inline_extent(number(x)?), block_extent(number(y)?))?;
        },
        _ => return Err(malformed("a cut-in heading needs both indent and line gap")),
    }
    match compact {
        Some("true") => Ok(Some(title.with_compact_foot()?)),
        None | Some("false") => Ok(Some(title)),
        _ => Err(malformed("expected a Boolean for compact-foot")),
    }
}

fn read_heading(
    fields: &Fields<'_, BlockField>,
) -> Result<Option<crate::document::BlockRole>, LayoutError> {
    use crate::{HeadingStart, document::BlockRole};
    let columns = fields.get(BlockField::Columns);
    let first = fields.get(BlockField::FirstColumn);
    let start = fields.get(BlockField::Start);
    let even = fields.get(BlockField::Even);
    let Some(span) = fields.get(BlockField::Span) else {
        if start.is_some() || even.is_some() || columns.is_some() || first.is_some() {
            return Err(malformed("a heading requires a line span"));
        }
        return Ok(None);
    };
    let boundary = [
        HeadingStart::Auto,
        HeadingStart::Column,
        HeadingStart::Page,
        HeadingStart::Recto,
        HeadingStart::Verso,
    ]
    .into_iter()
    .find(|value| value.name() == start.unwrap_or("auto"))
    .ok_or_else(unknown_field)?;
    let heading = crate::BlockHeading::new(number(span)?)?.with_start(boundary);
    let heading = match even {
        None | Some("keep") => heading,
        Some("move") => heading.move_from_even_page(),
        _ => return Err(unknown_field()),
    };
    let Some(columns) = columns else {
        if first.is_some() {
            return Err(malformed("a starting column requires a column span"));
        }
        return Ok(Some(BlockRole::Heading(heading)));
    };
    let mut title = crate::SpanningHeading::new(heading, number(columns)?)?;
    if let Some(index) = first {
        title = title.with_first_column(number(index)?)?;
    }
    Ok(Some(BlockRole::Spanning(title)))
}

fn read_furiwake_construct(rest: &str) -> Result<DocumentConstruct, LayoutError> {
    let fields = fields_of::<FuriwakeField>(rest)?;
    Ok(DocumentConstruct::Furiwake {
        range: required_range(&fields, FuriwakeField::Range)?,
        columns: number(
            fields
                .get(FuriwakeField::Columns)
                .ok_or_else(|| malformed("a furiwake construct states no column count"))?,
        )?,
        line_gap: non_negative_units(
            fields
                .get(FuriwakeField::LineGap)
                .ok_or_else(|| malformed("a furiwake construct states no line gap"))?,
            OptionKind::FuriwakeLineGap,
        )?,
    })
}

fn read_ruby_construct(rest: &str) -> Result<DocumentConstruct, LayoutError> {
    let fields = fields_of::<RubyField>(rest)?;
    let scale = RubyScaleFields::read(&fields)?;
    Ok(DocumentConstruct::Ruby {
        kind: fields
            .get(RubyField::Kind)
            .and_then(ruby_kind_of)
            .ok_or_else(|| malformed("a ruby construct states no kind"))?,
        base: required_range(&fields, RubyField::Base)?,
        annotation: fields
            .get(RubyField::Annotation)
            .ok_or_else(|| malformed("a ruby construct states no annotation"))?
            .to_owned(),
        runs: fields.get(RubyField::Runs).map_or_else(
            || Ok(Vec::new()),
            |value| {
                value
                    .split(',')
                    .map(|pair| {
                        let (base, annotation) = pair
                            .split_once(':')
                            .ok_or_else(|| malformed("a ruby run is not `base:annotation`"))?;
                        Ok(RubyRun::new(range_of(base)?, range_of(annotation)?))
                    })
                    .collect::<Result<Vec<_>, LayoutError>>()
            },
        )?,
        scale: match scale {
            RubyScaleFields::Inherited => None,
            RubyScaleFields::Explicit { inline, block } => Some(RubyScale {
                inline: EmFraction::new(number(inline)?),
                block: EmFraction::new(number(block)?),
            }),
        },
    })
}

fn validate_face_selections(faces: &[Face]) -> Result<(), LayoutError> {
    if !faces.is_empty() && faces.iter().filter(|face| face.selection.primary).count() != 1 {
        return Err(malformed(
            "a nonempty font library must name exactly one primary face",
        ));
    }
    let mut ranks = std::collections::BTreeSet::new();
    if !faces
        .iter()
        .all(|face| face.selection.fallback < faces.len() && ranks.insert(face.selection.fallback))
    {
        return Err(malformed(
            "fallback ranks must name each registration exactly once",
        ));
    }
    Ok(())
}

fn face_variations(text: &str) -> Result<Vec<FontVariation>, LayoutError> {
    const NIBBLE_BITS: u32 = 4;
    const HEX_PAIR_BYTES: usize = 2;
    let mut found = Vec::new();
    let mut tags = std::collections::BTreeSet::new();
    for setting in text.split(',') {
        let (encoded_tag, value) = setting
            .split_once(':')
            .ok_or_else(|| malformed("a face variation is not `hex-tag:value`"))?;
        let (pairs, remainder) = encoded_tag.as_bytes().as_chunks::<HEX_PAIR_BYTES>();
        let mut bytes = [0_u8; 4];
        if pairs.len() != bytes.len() || !remainder.is_empty() {
            return Err(malformed("a face variation tag is not eight hex digits"));
        }
        for (slot, [high, low]) in bytes.iter_mut().zip(pairs) {
            let (Some(high), Some(low)) = (hex_digit(*high), hex_digit(*low)) else {
                return Err(malformed("a face variation tag is not eight hex digits"));
            };
            *slot = (high << NIBBLE_BITS) | low;
        }
        let tag = match core::str::from_utf8(&bytes) {
            Ok(tag) => tag,
            Err(error) => {
                return Err(malformed(if error.error_len().is_some() {
                    "a face variation tag contains invalid UTF-8"
                } else {
                    "a face variation tag contains incomplete UTF-8"
                }));
            },
        };
        let tag = OpenTypeTag::try_new(tag)?;
        if !tags.insert(tag.bytes()) {
            return Err(malformed("a face states a variation axis more than once"));
        }
        let value = number::<i32>(value)?;
        if !(-MAX_UNITS_26_6..=MAX_UNITS_26_6).contains(&value) {
            return Err(LayoutError::invalid_option(
                OptionKind::Variation,
                "value must be representable in 26.6 fixed point",
            ));
        }
        found.push(FontVariation { tag, value });
    }
    Ok(found)
}

fn add_construct(
    builder: &mut DocumentBuilder,
    construct: DocumentConstruct,
) -> Result<(), LayoutError> {
    match construct {
        DocumentConstruct::Ruby {
            kind,
            base,
            annotation,
            runs,
            scale,
        } => match scale {
            Some(scale) => {
                builder.ruby(
                    base,
                    annotation,
                    crate::RubyOptions::new(kind)
                        .with_runs(runs)
                        .with_scale(scale),
                )?;
            },
            None => {
                builder.ruby(
                    base,
                    annotation,
                    crate::RubyOptions::new(kind).with_runs(runs),
                )?;
            },
        },
        DocumentConstruct::TateChuYoko(range) => {
            builder.tate_chu_yoko(range)?;
        },
        DocumentConstruct::Emphasis { range, mark } => {
            builder.emphasis_dots(range, mark)?;
        },
        DocumentConstruct::Warichu(range) => {
            builder.warichu(range)?;
        },
        DocumentConstruct::Furiwake {
            range,
            columns,
            line_gap,
        } => {
            builder.furiwake_in_units(range, columns, line_gap)?;
        },
        DocumentConstruct::Jidori { range, cells } => {
            builder.jidori(range, cells)?;
        },
        DocumentConstruct::ReferenceMark { range, mark } => {
            builder.reference_mark(range, mark)?;
        },
        DocumentConstruct::Script {
            range,
            annotation,
            position,
        } => {
            builder.script(range, annotation, position)?;
        },
        DocumentConstruct::Formula(range) => {
            builder.formula(range)?;
        },
    }
    Ok(())
}

fn field_of<K: Named>(token: &str) -> Result<Field<'_, K>, LayoutError> {
    let (name, raw) = token
        .split_once('=')
        .ok_or_else(|| malformed("a record field is not `name=value`"))?;
    Ok(Field {
        key: K::read(name).ok_or_else(unknown_field)?,
        value: unquote(raw)?,
        raw,
    })
}

fn fields_of<K: Named>(rest: &str) -> Result<Fields<'_, K>, LayoutError> {
    Fields::read(rest)
}

enum RubyScaleFields<'a> {
    Inherited,
    Explicit { inline: &'a str, block: &'a str },
}

impl<'a> RubyScaleFields<'a> {
    fn read(fields: &'a Fields<'_, RubyField>) -> Result<Self, LayoutError> {
        match (
            fields.get(RubyField::InlineScale),
            fields.get(RubyField::BlockScale),
        ) {
            (None, None) => Ok(Self::Inherited),
            (Some(inline), Some(block)) => Ok(Self::Explicit { inline, block }),
            _ => Err(malformed("a ruby scale states one axis of two")),
        }
    }
}

fn required_range<K: Named>(
    fields: &Fields<'_, K>,
    key: K,
) -> Result<core::ops::Range<usize>, LayoutError> {
    fields
        .get(key)
        .ok_or_else(|| malformed("a `construct` record states no range"))
        .and_then(range_of)
}

#[derive(Debug, Clone)]
struct TokenRanges<'a> {
    bytes: core::iter::Enumerate<core::slice::Iter<'a, u8>>,
    end: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QuoteState {
    Outside,
    Quoted,
    Escaped,
}

impl<'a> TokenRanges<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes: bytes.iter().enumerate(),
            end: bytes.len(),
        }
    }
}

impl Iterator for TokenRanges<'_> {
    type Item = core::ops::Range<usize>;

    fn next(&mut self) -> Option<Self::Item> {
        let mut start = None;
        let mut state = QuoteState::Outside;
        for (at, &byte) in self.bytes.by_ref() {
            if start.is_none() && byte.is_ascii_whitespace() {
                continue;
            }
            let token_start = *start.get_or_insert(at);
            match (state, byte) {
                (QuoteState::Escaped, _) | (QuoteState::Outside, b'"') => {
                    state = QuoteState::Quoted;
                },
                (QuoteState::Quoted, b'\\') => state = QuoteState::Escaped,
                (QuoteState::Quoted, b'"') => state = QuoteState::Outside,
                (QuoteState::Outside, byte) if byte.is_ascii_whitespace() => {
                    return Some(token_start..at);
                },
                (QuoteState::Outside | QuoteState::Quoted, _) => {},
            }
        }
        start.map(|token_start| token_start..self.end)
    }
}

#[derive(Debug, Clone)]
struct Tokens<'a> {
    rest: &'a str,
    ranges: TokenRanges<'a>,
}

impl<'a> Iterator for Tokens<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<Self::Item> {
        self.rest.get(self.ranges.next()?)
    }
}

fn tokens(rest: &str) -> Tokens<'_> {
    Tokens {
        rest,
        ranges: TokenRanges::new(rest.as_bytes()),
    }
}

/// Read one value, removing quotes and the five escapes if it has them.
fn unquote(value: &str) -> Result<String, LayoutError> {
    let Some(inner) = value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    else {
        return Ok(value.to_owned());
    };
    let mut out = String::with_capacity(inner.len());
    let mut characters = inner.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            out.push(character);
            continue;
        }
        let Some(escaped) = characters.next().and_then(unescape) else {
            return Err(malformed("a quoted value carries an unknown escape"));
        };
        out.push(escaped);
    }
    Ok(out)
}

/// Take the `start..end` a span, paragraph style or policy record begins with.
fn leading_range(rest: &str) -> Result<(core::ops::Range<usize>, &str), LayoutError> {
    let rest = rest.trim_start();
    let (head, tail) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    Ok((range_of(head)?, tail))
}

fn range_of(text: &str) -> Result<core::ops::Range<usize>, LayoutError> {
    let (start, end) = text
        .trim()
        .split_once("..")
        .ok_or_else(|| malformed("a range is not `start..end`"))?;
    Ok(number::<usize>(start)?..number::<usize>(end)?)
}

fn number<T: core::str::FromStr>(text: &str) -> Result<T, LayoutError> {
    let Ok(value) = text.trim().parse() else {
        return Err(malformed(
            "a numeric field is not a number this format can hold",
        ));
    };
    Ok(value)
}

fn positive_units(text: &str, option: OptionKind) -> Result<Positive26_6, LayoutError> {
    let value = number::<i32>(text)?;
    if value > MAX_UNITS_26_6 {
        return Err(LayoutError::invalid_option(
            option,
            "value must be positive and representable in 26.6 fixed point",
        ));
    }
    Positive26_6::from_raw(value).ok_or_else(|| {
        LayoutError::invalid_option(
            option,
            "value must be positive and representable in 26.6 fixed point",
        )
    })
}

fn non_negative_units(text: &str, option: OptionKind) -> Result<i32, LayoutError> {
    let value = number::<i32>(text)?;
    if !(0_i32..=MAX_UNITS_26_6).contains(&value) {
        return Err(LayoutError::invalid_option(
            option,
            "value must be non-negative and representable in 26.6 fixed point",
        ));
    }
    Ok(value)
}

fn widow_of(text: &str) -> Result<Widow, LayoutError> {
    if text == "allow" {
        return Ok(Widow::Allow);
    }
    Ok(Widow::MinimumClusters(number(text)?))
}

fn tag_of(text: &str) -> Result<OpenTypeTag, LayoutError> {
    let Ok(four) = <[u8; 4]>::try_from(text.as_bytes()) else {
        return Err(malformed("an OpenType tag is not four characters"));
    };
    Ok(OpenTypeTag(four))
}

fn feature_of(text: &str) -> Result<OpenTypeFeature, LayoutError> {
    let (tag, value) = text
        .split_once(['=', ':'])
        .ok_or_else(|| malformed("a feature is not `tag=value`"))?;
    Ok(OpenTypeFeature {
        tag: tag_of(tag.trim())?,
        value: number(value)?,
    })
}

fn variation_of(text: &str) -> Result<FontVariation, LayoutError> {
    let (tag, value) = text
        .split_once(['=', ':'])
        .ok_or_else(|| malformed("a variation is not `tag=value`"))?;
    let value = number::<i32>(value)?;
    if !(-MAX_UNITS_26_6..=MAX_UNITS_26_6).contains(&value) {
        return Err(LayoutError::invalid_option(
            OptionKind::Variation,
            "value must be representable in 26.6 fixed point",
        ));
    }
    Ok(FontVariation {
        tag: tag_of(tag.trim())?,
        value,
    })
}

fn feature_list(text: &str) -> Result<Vec<OpenTypeFeature>, LayoutError> {
    text.split(',').map(feature_of).collect()
}

fn variation_list(text: &str) -> Result<Vec<FontVariation>, LayoutError> {
    text.split(',').map(variation_of).collect()
}

/// Split a quoted, comma-separated list of strings, as a span's families are written.
fn string_list(raw: &str) -> Result<Vec<String>, LayoutError> {
    let mut found = Vec::new();
    let mut current = String::new();
    let (mut quoted, mut escaped) = (false, false);
    for character in raw.chars() {
        if escaped {
            escaped = false;
            current.push(character);
            continue;
        }
        match character {
            '\\' if quoted => {
                escaped = true;
                current.push(character);
            },
            '\\' => return Err(malformed("a string list carries an escape outside quotes")),
            '"' => {
                quoted = !quoted;
                current.push(character);
            },
            ',' if !quoted => {
                found.push(unquote(&current)?);
                current.clear();
            },
            _ => current.push(character),
        }
    }
    if quoted || escaped {
        return Err(malformed("a string list has an unterminated quoted value"));
    }
    if !current.is_empty() {
        found.push(unquote(&current)?);
    }
    Ok(found)
}

fn digest_of(text: &str) -> Result<[u8; 32], LayoutError> {
    const HEX_DIGITS_PER_BYTE: usize = 2;
    const SHA256_BYTES: usize = 32;
    const NIBBLE_BITS: u32 = 4;
    let (pairs, remainder) = text.as_bytes().as_chunks::<HEX_DIGITS_PER_BYTE>();
    if pairs.len() != SHA256_BYTES || !remainder.is_empty() {
        return Err(malformed("a SHA-256 field is not sixty-four hex digits"));
    }
    let mut digest = [0_u8; SHA256_BYTES];
    for (slot, [high, low]) in digest.iter_mut().zip(pairs) {
        let (Some(high), Some(low)) = (hex_digit(*high), hex_digit(*low)) else {
            return Err(malformed("a SHA-256 field is not sixty-four hex digits"));
        };
        *slot = (high << NIBBLE_BITS) | low;
    }
    Ok(digest)
}

const fn hex_digit(byte: u8) -> Option<u8> {
    const FIRST_HEX_LETTER_VALUE: u8 = 10;
    match byte {
        b'0'..=b'9' => byte.checked_sub(b'0'),
        b'a'..=b'f' => match byte.checked_sub(b'a') {
            Some(value) => value.checked_add(FIRST_HEX_LETTER_VALUE),
            None => None,
        },
        b'A'..=b'F' => match byte.checked_sub(b'A') {
            Some(value) => value.checked_add(FIRST_HEX_LETTER_VALUE),
            None => None,
        },
        _ => None,
    }
}

#[cfg(kani)]
mod kani_laws;

#[cfg(test)]
mod tests {
    use super::{
        BreakKind, Bundle, ConstructKind, FORMAT, Face, FaceField, FaceSelection, FuriwakeField,
        JidoriField, LimitField, MarkField, Named, Once, OptionField, ParagraphField, RangeField,
        Reader, RecordKind, RubyField, RubyScaleFields, ScriptField, SpanField, TabStopField,
        alignment_name, alignment_of, base_direction_name, base_direction_of, digest_of,
        feature_of, field_of, fields_of, frame_name, frame_of, malformed, non_negative_units,
        positive_units, range_of, read, role_name, role_of, ruby_kind_name, ruby_kind_of,
        script_position_name, script_position_of, sha256, slant_name, slant_of, string_list,
        tab_alignment_name, tab_alignment_of, tag_of, tokens, unquote, variation_of, widow_of,
        write, write_records, writing_mode_name, writing_mode_of,
    };
    use crate::document::TextRole;
    use crate::lengths::layout_options;
    use crate::{
        Alignment, BaseDirection, DocumentBuilder, FontLibrary, FontSlant, FontStyle,
        FontSynthesis, MetricsFrame, OptionKind, ParagraphStyle, RubyKind, ScriptPosition,
        TabAlignment, Widow, WritingMode,
    };

    fn accepted<T, E: core::fmt::Debug>(result: Result<T, E>, context: &str) -> T {
        match result {
            Ok(value) => value,
            Err(error) => panic!("{context}: {error:?}"),
        }
    }

    fn rejected<T, E>(result: Result<T, E>, context: &str) {
        match result {
            Err(error) => drop(error),
            Ok(value) => {
                drop(value);
                panic!("{context}");
            },
        }
    }

    fn record_is_total(prefix: &[&str], record: &str) {
        let mut reader = Reader::new();
        for line in prefix {
            accepted(reader.record(line), line);
        }
        if let Err(error) = reader.record(record) {
            assert!(!error.code().is_empty(), "{record:?}");
        }
    }

    fn exercise_record(prefix: &[&str], record: &str) {
        let mut reader = Reader::new();
        for line in prefix {
            accepted(reader.record(line), line);
        }
        accepted(reader.record(record), record);

        let starts = record.char_indices().map(|(at, _)| at);
        let ends = record
            .char_indices()
            .map(|(at, _)| at)
            .skip(1)
            .chain(core::iter::once(record.len()));
        for (start, end) in starts.zip(ends) {
            let mut removed = record.to_owned();
            removed.replace_range(start..end, "");
            record_is_total(prefix, &removed);
            for replacement in [" ", "=", "\"", "\\", ".", ",", ":", "x"] {
                let mut replaced = record.to_owned();
                replaced.replace_range(start..end, replacement);
                record_is_total(prefix, &replaced);
            }
        }
        for shortened in record
            .char_indices()
            .filter_map(|(end, _)| record.get(..end))
        {
            record_is_total(prefix, shortened);
        }
        let words: Vec<&str> = record.split_ascii_whitespace().collect();
        for removed in 0_usize..words.len() {
            let edited = words
                .iter()
                .enumerate()
                .filter_map(|(at, word)| (at != removed).then_some(*word))
                .collect::<Vec<_>>()
                .join(" ");
            record_is_total(prefix, &edited);
        }
    }

    fn rejected_bundle(records: &str) {
        let bundle = format!("{FORMAT}\n{records}");
        rejected(read(&bundle), records);
    }

    fn names_are_bijective<K: Named + core::fmt::Debug>() {
        for &value in K::ALL {
            assert_eq!(K::read(value.name()), Some(value));
        }
        for &left in K::ALL {
            for &right in K::ALL {
                assert_eq!(left == right, left.name() == right.name());
            }
        }
        assert_eq!(K::read("\0"), None);
    }

    fn unknown_fields_are_refused<K: Named>() {
        rejected(fields_of::<K>("\0=1"), "unknown field");
    }

    fn vocabulary_round_trips<T, N>(
        values: impl IntoIterator<Item = T>,
        name: impl Fn(T) -> N,
        read: impl Fn(&str) -> Option<T>,
    ) where
        T: Copy + core::fmt::Debug + PartialEq,
        N: AsRef<str>,
    {
        for value in values {
            assert_eq!(read(name(value).as_ref()), Some(value));
        }
    }

    #[test]
    fn every_name_this_format_writes_is_a_name_it_reads() {
        vocabulary_round_trips(WritingMode::ALL, writing_mode_name, writing_mode_of);
        vocabulary_round_trips(Alignment::ALL, alignment_name, alignment_of);
        vocabulary_round_trips(BaseDirection::ALL, base_direction_name, base_direction_of);
        vocabulary_round_trips(
            [
                TabAlignment::Start,
                TabAlignment::Center,
                TabAlignment::End,
                TabAlignment::Character('.'),
                TabAlignment::Character('。'),
                TabAlignment::Character('"'),
            ],
            tab_alignment_name,
            tab_alignment_of,
        );
        vocabulary_round_trips(FontSlant::ALL, slant_name, slant_of);
        vocabulary_round_trips(TextRole::ALL, role_name, role_of);
        vocabulary_round_trips(MetricsFrame::ALL, frame_name, frame_of);
        vocabulary_round_trips(RubyKind::ALL, ruby_kind_name, ruby_kind_of);
        vocabulary_round_trips(
            ScriptPosition::ALL,
            script_position_name,
            script_position_of,
        );
        assert_eq!(alignment_of("centered"), None);
        assert_eq!(role_of(""), None);
        assert_eq!(tab_alignment_of("character:"), None);
    }

    #[test]
    fn the_record_grammar_is_closed_and_unambiguous() {
        macro_rules! names {
            ($($name:ty),+ $(,)?) => {
                $(names_are_bijective::<$name>();)+
            };
        }
        macro_rules! fields {
            ($($name:ty),+ $(,)?) => {
                $(unknown_fields_are_refused::<$name>();)+
            };
        }
        names!(RecordKind, BreakKind, ConstructKind);
        names!(
            super::BlockField,
            super::ImageField,
            super::TableField,
            super::LabelField,
            OptionField,
            LimitField,
            TabStopField,
            FaceField,
            SpanField,
            ParagraphField,
            RubyField,
            RangeField,
            MarkField,
            FuriwakeField,
            JidoriField,
            ScriptField,
        );
        fields!(
            super::BlockField,
            super::ImageField,
            super::TableField,
            super::LabelField,
            OptionField,
            LimitField,
            TabStopField,
            FaceField,
            SpanField,
            ParagraphField,
            RubyField,
            RangeField,
            MarkField,
            FuriwakeField,
            JidoriField,
            ScriptField,
        );

        let mut once = Once::empty();
        accepted(once.set(1_u8, malformed("duplicate")), "first value");
        rejected(once.set(2_u8, malformed("duplicate")), "duplicate value");
        assert_eq!(once.required(malformed("missing")), Ok(1_u8));

        let inline = accepted(
            fields_of::<RubyField>("inline-scale=1"),
            "inline scale field",
        );
        let block = accepted(fields_of::<RubyField>("block-scale=1"), "block scale field");
        rejected(RubyScaleFields::read(&inline), "unpaired inline scale");
        rejected(RubyScaleFields::read(&block), "unpaired block scale");

        let mut reader = Reader::new();
        for record in ["unknown", "break unknown 0", "construct unknown range=0..1"] {
            rejected(reader.record(record), record);
        }
    }

    #[test]
    fn a_quoted_value_survives_the_characters_that_would_break_the_format() {
        for value in [
            "",
            "plain",
            "with space",
            "quote\" inside",
            "back\\slash",
            "line\nbreak",
            "tab\there",
            "carriage\rreturn",
            "日本語のテキスト",
            "\"=\" and , and #",
        ] {
            let mut written = String::new();
            super::quote(&mut written, value);
            assert_eq!(unquote(&written).as_deref(), Ok(value), "{value:?}");
            assert!(!written.contains('\r'));
            assert!(!written.contains('\t'));
        }
        assert_eq!(unquote("start").as_deref(), Ok("start"));
        rejected(unquote("\"\\q\""), "unknown escape");
    }

    #[test]
    fn a_record_splits_on_whitespace_outside_quotes_only() {
        assert_eq!(tokens("a=1 b=2").collect::<Vec<_>>(), ["a=1", "b=2"]);
        assert_eq!(
            tokens("family=\"Noto Sans JP\" weight=400").collect::<Vec<_>>(),
            ["family=\"Noto Sans JP\"", "weight=400"]
        );
        assert_eq!(
            tokens("  spaced   out  ").collect::<Vec<_>>(),
            ["spaced", "out"]
        );
        assert_eq!(tokens("").collect::<Vec<_>>(), Vec::<&str>::new());
        assert_eq!(
            tokens("\"quoted token\" next").collect::<Vec<_>>(),
            ["\"quoted token\"", "next"]
        );
        assert_eq!(
            tokens("mark=\"a\\\" b\" next=1").collect::<Vec<_>>(),
            ["mark=\"a\\\" b\"", "next=1"]
        );
        assert_eq!(
            string_list("\"Noto Sans JP\",\"Tinos\""),
            Ok(vec![String::from("Noto Sans JP"), String::from("Tinos")])
        );
        assert_eq!(
            string_list("\"one, two\""),
            Ok(vec![String::from("one, two")])
        );
        assert_eq!(
            string_list("\\,\"Noto Sans JP\""),
            Err(malformed("a string list carries an escape outside quotes"))
        );
        assert_eq!(
            string_list("\"Noto Sans JP"),
            Err(malformed("a string list has an unterminated quoted value"))
        );
        assert_eq!(string_list(""), Ok(Vec::new()));
        assert_eq!(
            string_list("\"\\q\",plain"),
            Err(malformed("a quoted value carries an unknown escape"))
        );
        assert_eq!(
            string_list("plain,\"\\q\""),
            Err(malformed("a quoted value carries an unknown escape"))
        );
    }

    #[test]
    fn scalar_fields_accept_their_edges_and_refuse_every_malformed_shape() {
        rejected(field_of::<OptionField>("broken"), "field without equals");
        rejected(
            field_of::<OptionField>("language=\"\\q\""),
            "field with unknown escape",
        );
        for value in ["broken", "x..1", "0..x"] {
            rejected(range_of(value), value);
        }
        rejected(tag_of("abc"), "short tag");
        for value in ["kern", "abc=1", "kern=x"] {
            rejected(feature_of(value), value);
        }
        for value in ["wght", "abc=1", "wght=x", "wght=536870849"] {
            rejected(variation_of(value), value);
        }
        rejected(widow_of("x"), "invalid widow policy");

        for value in ["x", "0", "-1", "536870849"] {
            rejected(positive_units(value, OptionKind::FontSize), value);
        }
        assert_eq!(
            positive_units("536870848", OptionKind::FontSize).map(super::Positive26_6::raw),
            Ok(536_870_848_i32)
        );
        for value in ["x", "-1", "536870849"] {
            rejected(non_negative_units(value, OptionKind::LineGap), value);
        }
        assert_eq!(non_negative_units("0", OptionKind::LineGap), Ok(0_i32));
        assert_eq!(
            non_negative_units("536870848", OptionKind::LineGap),
            Ok(536_870_848_i32)
        );

        rejected(digest_of(""), "empty digest");
        rejected(digest_of(&"0".repeat(63)), "short digest");
        rejected(digest_of(&"0".repeat(65)), "long digest");
        for invalid_at in 0_usize..64_usize {
            let invalid: String = (0_usize..64_usize)
                .map(|at| if at == invalid_at { 'g' } else { '0' })
                .collect();
            rejected(digest_of(&invalid), &invalid_at.to_string());
        }
        assert_eq!(digest_of(&"Ff".repeat(32)), Ok([0xff_u8; 32]));
    }

    #[test]
    fn sha256_wrapper_preserves_the_digest() {
        assert_eq!(
            digest_of("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
            Ok(sha256::digest(&[]))
        );
    }

    #[test]
    fn every_record_parser_is_total_under_single_edits() {
        let none: &[&str] = &[];
        let option: &[&str] = &["option line-extent=64 font-size=64"];
        let paragraph: &[&str] = &["paragraph-style 0..1 tab-stops=stated"];
        for (prefix, record) in [
            (none, "text \"a\""),
            (
                none,
                "option line-extent=64 font-size=64 writing-mode=horizontal-tb alignment=start base-direction=auto line-gap=0 tab-width=4 first-line-indent=0 widow=allow ruby-inline=360 ruby-block=360 language=ja",
            ),
            (
                option,
                "limits input-bytes=1 fonts=1 font-bytes=1 paragraphs=1 runs=1 glyphs=1 constructs=1 core-operations=1",
            ),
            (none, "policy kinsoku.level=loose"),
            (none, "feature kern=1"),
            (none, "variation wght=1"),
            (none, "tab-stop position=64 alignment=start"),
            (
                none,
                "face family=a weight=400 width=100 slant=normal index=0 bytes=0 sha256=0000000000000000000000000000000000000000000000000000000000000000",
            ),
            (
                none,
                "span 0..1 families=a,b weight=400 width=100 slant=normal size=64 language=ja role=plain frame=auto inline-scale=360 block-scale=360 features=kern:1 variations=wght:1",
            ),
            (
                none,
                "paragraph-style 0..1 line-extent=64 alignment=start first-line-indent=0 widow=allow tab-stops=stated",
            ),
            (
                paragraph,
                "paragraph-tab-stop 0..1 position=64 alignment=start",
            ),
            (paragraph, "paragraph-policy 0..1 kinsoku.level=loose"),
            (none, "break mandatory 0"),
            (none, "break discretionary 0"),
            (none, "break prohibited 0"),
            (
                none,
                "construct ruby kind=mono base=0..1 annotation=a inline-scale=1 block-scale=1 runs=0..1:0..1",
            ),
            (none, "construct tate-chu-yoko range=0..1"),
            (none, "construct emphasis range=0..1 mark=x"),
            (none, "construct warichu range=0..1"),
            (none, "construct furiwake range=0..1 columns=2 line-gap=0"),
            (none, "construct jidori range=0..1 cells=1"),
            (none, "construct reference-mark range=0..1 mark=x"),
            (
                none,
                "construct script annotation=x position=superscript range=0..1",
            ),
            (none, "construct formula range=0..1"),
        ] {
            exercise_record(prefix, record);
        }
        rejected(
            fields_of::<TabStopField>("position=one position=two"),
            "duplicate field",
        );
    }

    #[test]
    fn finishing_propagates_every_builder_refusal() {
        let option = "option line-extent=64 font-size=64";
        rejected_bundle(option);
        rejected_bundle("text a");
        rejected_bundle(&format!(
            "text a\n{option}\npolicy kinsoku.level=very-strict"
        ));
        rejected_bundle(&format!("text a\n{option}\nspan 1..2"));
        rejected_bundle(&format!("text a\n{option}\nparagraph-style 1..2"));
        for record in [
            "break mandatory 1",
            "break discretionary 1",
            "break prohibited 1",
            "construct ruby kind=mono base=1..2 annotation=x",
            "construct ruby kind=mono base=1..2 annotation=x inline-scale=360 block-scale=360",
            "construct tate-chu-yoko range=1..2",
            "construct emphasis range=1..2 mark=x",
            "construct warichu range=1..2",
            "construct furiwake range=1..2 columns=2 line-gap=0",
            "construct jidori range=1..2 cells=1",
            "construct reference-mark range=1..2 mark=x",
            "construct script range=1..2 annotation=x position=superscript",
            "construct formula range=1..2",
        ] {
            rejected_bundle(&format!("text a\n{option}\n{record}"));
        }
        rejected_bundle(&format!(
            "text ab\n{option}\nbreak mandatory 1\nbreak prohibited 1"
        ));
    }

    #[test]
    fn a_malformed_bundle_is_refused_by_code() {
        for (text, code) in [
            ("", "replay.unknown-format"),
            ("jlreq.replay/9\n", "replay.unknown-format"),
            (
                concat!("jlreq.replay/1\n", "text \"a\"\n"),
                "replay.malformed-record",
            ),
            (
                concat!("jlreq.replay/1\n", "nonsense 1\n"),
                "replay.malformed-record",
            ),
            (
                concat!(
                    "jlreq.replay/1\n",
                    "text \"a\"\n",
                    "option line-extent=6400 font-size=1024 hue=blue\n"
                ),
                "replay.unknown-field",
            ),
            (
                concat!(
                    "jlreq.replay/1\n",
                    "text \"a\"\n",
                    "option line-extent=0 font-size=1024\n"
                ),
                "option.line-extent",
            ),
            (
                concat!(
                    "jlreq.replay/1\n",
                    "text \"a\"\n",
                    "option line-extent=6400 font-size=1024\n",
                    "policy kinsoku.level=quite-loose\n"
                ),
                "style.unknown-answer",
            ),
        ] {
            let error = read(text).expect_err("this bundle is not one");
            assert_eq!(error.code(), code, "{text:?}");
        }
    }

    /// An empty library writes no faces, and a bundle with none mismatches nothing.
    #[test]
    fn a_bundle_without_faces_states_no_face_identity() {
        let builder = DocumentBuilder::new("あ");
        let document = builder.build().expect("one cluster is a document");
        let options = layout_options(64.0, 16.0).expect("valid options");
        let fonts = FontLibrary::new();
        let written = write(&document, &options, &fonts);
        assert!(written.starts_with(FORMAT));
        assert!(!written.contains("\nface "));
        let bundle: Bundle = read(&written).expect("its own output");
        assert_eq!(bundle.faces(), []);
        assert_eq!(bundle.mismatched_faces(&fonts), Vec::<&Face>::new());
        assert_eq!(bundle.document(), &document);
        assert_eq!(bundle.options(), &options);
    }

    #[test]
    fn face_identity_requires_every_component() {
        let mut fonts = FontLibrary::new();
        fonts
            .register_face(
                std::sync::Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF),
                crate::FontFaceOptions::new("Family", FontStyle::NORMAL).with_index(0_u32),
            )
            .unwrap();
        let resource = fonts.fonts().first().unwrap();
        let face = Face {
            family: resource.family().to_owned(),
            style: resource.style(),
            index: resource.face_index(),
            bytes: resource.bytes().len(),
            digest: sha256::digest(resource.bytes()),
            selection: FaceSelection {
                primary: true,
                fallback: 0,
            },
            default_variations: Vec::new(),
            synthesis: FontSynthesis::default(),
        };
        assert!(face.matches(resource));

        let mut wrong_family = face.clone();
        wrong_family.family = String::from("Other");
        assert!(!wrong_family.matches(resource));

        let mut wrong_style = face;
        wrong_style.style = FontStyle::new(700_u16, 100_u16, FontSlant::Normal);
        assert!(!wrong_style.matches(resource));
    }

    #[test]
    fn an_unstated_paragraph_tab_list_stays_unstated() {
        let mut builder = DocumentBuilder::new("a");
        builder
            .paragraph_style(
                0_usize..1_usize,
                ParagraphStyle::new().with_widow(Widow::Allow),
            )
            .unwrap();
        let document = builder.build().unwrap();
        let mut written = String::new();
        write_records(&mut written, &document);
        assert!(written.contains("paragraph-style 0..1 widow=allow\n"));
        assert!(!written.contains("tab-stops=stated"));
    }

    #[test]
    fn paragraph_children_are_resolved_by_range() {
        let option = "option line-extent=64 font-size=64";
        let text = format!(
            "{FORMAT}\ntext a\n{option}\nparagraph-policy 0..1 kinsoku.level=loose\nparagraph-tab-stop 0..1 position=64 alignment=start\nparagraph-style 0..1"
        );
        let bundle = read(&text).unwrap();
        let written = write(bundle.document(), bundle.options(), &FontLibrary::new());
        assert!(written.contains("paragraph-tab-stop 0..1 position=64 alignment=start"));
        assert!(written.contains("paragraph-policy 0..1 kinsoku.level=loose"));

        for records in [
            format!("text a\n{option}\nparagraph-tab-stop 0..1 position=64 alignment=start"),
            format!("text a\n{option}\nparagraph-policy 0..1 kinsoku.level=loose"),
            format!(
                "text a\n{option}\nparagraph-style 0..1\nparagraph-policy 0..1 kinsoku.level=very-strict"
            ),
            format!("text a\ntext b\n{option}"),
            format!("text a\n{option}\n{option}"),
            format!("text a\n{option}\nlimits fonts=1\nlimits fonts=1"),
        ] {
            rejected_bundle(&records);
        }
    }
}
