// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

#[cfg(kani)]
mod kani_laws;

mod illustrations;
mod tables;
pub use illustrations::{Anchor, Illustration, PlacedIllustration};
pub(crate) use illustrations::{Anchored, PictureFlow};
pub use tables::{Table, TableFragment};

use std::ops::Range;

use crate::units::{Positive26_6, non_negative};
use crate::{
    Alignment, FontSize, FontStyle, FontVariation, GlyphScale, LayoutError, LineExtent,
    OpenTypeFeature, OptionKind, RubyKind, RubyRun, RubyScale, ScriptPosition, TabStop, Widow,
};

const SPAN_RANGE_MESSAGE: &str =
    "a span range must be non-empty, inside the text, and on character boundaries";
const CONSTRUCT_RANGE_MESSAGE: &str =
    "a construct range must be non-empty, inside the text, and on character boundaries";
const MIN_FURIWAKE_COLUMNS: u16 = 2;

/// Conservative semantic classification that cannot always be inferred from text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TextRole {
    /// Ordinary prose; conservative inference stays enabled.
    Text,
    /// Ordinary prose with inference suppressed.
    ///
    /// Use this to state "classify nothing here" — for example, an `!` that must not be read as a dividing punctuation mark.
    Plain,
    /// A numeral treated as one grouped Japanese numeral.
    GroupedNumeral,
    /// A unit-symbol character.
    UnitSymbol,
    /// A quantity symbol.
    QuantitySymbol,
    /// Mathematical or chemical notation.
    Formula,
    /// A bracket delimiting warichu.
    WarichuBracket,
    /// A decimal point between digits.
    DecimalPoint,
    /// A digit-group separator between digits.
    DigitGroupSeparator,
    /// A sentence-medial dividing punctuation mark (JLReq 3.1.6).
    SentenceMedial,
    /// A sentence-ending dividing punctuation mark.
    SentenceTerminator,
}

impl TextRole {
    test_unit_variants!(pub(crate) const ALL = [
        Text,
        Plain,
        GroupedNumeral,
        UnitSymbol,
        QuantitySymbol,
        Formula,
        WarichuBracket,
        DecimalPoint,
        DigitGroupSeparator,
        SentenceMedial,
        SentenceTerminator,
    ]);

    pub(crate) const fn core(self) -> jlreq_core::ClusterRole {
        match self {
            Self::Text | Self::Plain => jlreq_core::ClusterRole::Text,
            Self::GroupedNumeral => jlreq_core::ClusterRole::GroupedNumeral,
            Self::UnitSymbol => jlreq_core::ClusterRole::UnitSymbol,
            Self::QuantitySymbol => jlreq_core::ClusterRole::QuantitySymbol,
            Self::Formula => jlreq_core::ClusterRole::Formula,
            Self::WarichuBracket => jlreq_core::ClusterRole::WarichuBracket,
            Self::DecimalPoint => jlreq_core::ClusterRole::DecimalPoint,
            Self::DigitGroupSeparator => jlreq_core::ClusterRole::DigitGroupSeparator,
            Self::SentenceMedial => jlreq_core::ClusterRole::SentenceMedial,
            Self::SentenceTerminator => jlreq_core::ClusterRole::SentenceTerminator,
        }
    }
}

/// The metrics virtual body (仮想ボディ) asserted for a span's clusters.
///
/// The frame drives JLReq spacing classification.
/// `Auto` keeps the built-in heuristic — full-em for single Japanese or emoji characters, proportional otherwise — and the explicit values override it, including for scripts the heuristic does not recognize.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MetricsFrame {
    /// Use the built-in per-character heuristic.
    Auto,
    /// Treat every cluster as a full-em body.
    FullEm,
    /// Treat every cluster as proportional.
    Proportional,
    /// Treat every cluster as a half-em body.
    HalfEm,
}

impl MetricsFrame {
    test_unit_variants!(pub(crate) const ALL = [Auto, FullEm, Proportional, HalfEm]);
}

/// Span-scoped layout selections.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpanStyle {
    pub(crate) families: Vec<String>,
    pub(crate) font_style: FontStyle,
    pub(crate) font_size: Option<Positive26_6>,
    pub(crate) language: Option<String>,
    pub(crate) features: Vec<OpenTypeFeature>,
    pub(crate) variations: Vec<FontVariation>,
    pub(crate) role: TextRole,
    pub(crate) frame: MetricsFrame,
    pub(crate) scale: GlyphScale,
}

impl SpanStyle {
    /// No explicit span overrides.
    #[must_use]
    pub const fn plain() -> Self {
        Self {
            families: Vec::new(),
            font_style: FontStyle::NORMAL,
            font_size: None,
            language: None,
            features: Vec::new(),
            variations: Vec::new(),
            role: TextRole::Text,
            frame: MetricsFrame::Auto,
            scale: GlyphScale::NONE,
        }
    }

    /// Add a preferred family ahead of normal fallback.
    #[must_use]
    pub fn with_family(mut self, family: impl Into<String>) -> Self {
        self.families.push(family.into());
        self
    }

    /// Replace every preferred family.
    /// An empty iterator clears them.
    #[must_use]
    pub fn with_families<I, S>(mut self, families: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.families = families.into_iter().map(Into::into).collect();
        self
    }

    /// Set requested family matching attributes.
    #[must_use]
    pub const fn with_font_style(mut self, style: FontStyle) -> Self {
        self.font_style = style;
        self
    }

    /// Override the main font size for this span.
    #[must_use]
    pub const fn with_font_size(mut self, value: FontSize) -> Self {
        self.font_size = Some(value.0);
        self
    }

    /// Override shaping language for this span.
    ///
    /// # Errors
    ///
    /// [`LayoutError::InvalidOption`] when `value` is empty or longer than 63 bytes.
    /// The same error refuses any byte outside ASCII alphanumerics and the hyphen.
    pub fn with_language(mut self, value: impl Into<String>) -> Result<Self, LayoutError> {
        let value = value.into();
        if value.is_empty()
            || value.len() > 63
            || !value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        {
            return Err(LayoutError::invalid_option(
                OptionKind::Language,
                "language must be a non-empty ASCII language tag of at most 63 bytes",
            ));
        }
        self.language = Some(value);
        Ok(self)
    }

    /// Add a span-specific OpenType feature.
    #[must_use]
    pub fn with_feature(mut self, value: OpenTypeFeature) -> Self {
        self.features.push(value);
        self
    }

    /// Replace every span-specific OpenType feature.
    /// An empty iterator clears them.
    #[must_use]
    pub fn with_features<I>(mut self, values: I) -> Self
    where
        I: IntoIterator<Item = OpenTypeFeature>,
    {
        self.features = values.into_iter().collect();
        self
    }

    /// Add a span-specific variable-font axis value.
    #[must_use]
    pub fn with_variation(mut self, value: FontVariation) -> Self {
        self.variations.push(value);
        self
    }

    /// Replace every span-specific variable-font axis value.
    /// An empty iterator clears them.
    #[must_use]
    pub fn with_variations<I>(mut self, values: I) -> Self
    where
        I: IntoIterator<Item = FontVariation>,
    {
        self.variations = values.into_iter().collect();
        self
    }

    /// Assert a semantic classification instead of relying on conservative inference.
    #[must_use]
    pub const fn with_role(mut self, value: TextRole) -> Self {
        self.role = value;
        self
    }

    /// Assert the metrics virtual body instead of the per-character heuristic.
    #[must_use]
    pub const fn with_frame(mut self, value: MetricsFrame) -> Self {
        self.frame = value;
        self
    }

    /// Narrow or flatten this span's characters against the size they are declared at.
    ///
    /// JLReq describes no such processing; see [`GlyphScale`] for what this is and what it is not.
    /// [`GlyphScale::NONE`], the default, leaves the face as it states itself.
    #[must_use]
    pub const fn with_scale(mut self, value: GlyphScale) -> Self {
        self.scale = value;
        self
    }

    /// Preferred families ahead of normal fallback, in request order.
    #[must_use]
    pub fn families(&self) -> &[String] {
        &self.families
    }

    /// Requested family matching attributes.
    #[must_use]
    pub const fn font_style(&self) -> FontStyle {
        self.font_style
    }

    /// Span font-size override, when one is set.
    #[must_use]
    pub fn font_size(&self) -> Option<FontSize> {
        self.font_size.map(FontSize)
    }

    /// Span shaping-language override, when one is set.
    #[must_use]
    pub fn language(&self) -> Option<&str> {
        self.language.as_deref()
    }

    /// Span-specific OpenType features, in application order.
    #[must_use]
    pub fn features(&self) -> &[OpenTypeFeature] {
        &self.features
    }

    /// Span-specific variable-font axis values, in application order.
    #[must_use]
    pub fn variations(&self) -> &[FontVariation] {
        &self.variations
    }

    /// Asserted semantic classification.
    #[must_use]
    pub const fn role(&self) -> TextRole {
        self.role
    }

    /// Asserted metrics virtual body.
    #[must_use]
    pub const fn frame(&self) -> MetricsFrame {
        self.frame
    }

    /// The narrowing or flattening this span declared.
    #[must_use]
    pub const fn scale(&self) -> GlyphScale {
        self.scale
    }
}

/// Paragraph-scoped overrides.
/// Unset controls inherit [`crate::LayoutOptions`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParagraphStyle {
    pub(crate) line_extent: Option<Positive26_6>,
    pub(crate) alignment: Option<Alignment>,
    pub(crate) style: Option<jlreq_core::Style>,
    pub(crate) first_line_indent: Option<i32>,
    pub(crate) widow: Option<Widow>,
    pub(crate) tab_stops: Option<Vec<TabStop>>,
}

impl ParagraphStyle {
    /// No paragraph overrides.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Override the available inline length for these paragraphs.
    #[must_use]
    pub const fn with_line_extent(mut self, value: LineExtent) -> Self {
        self.line_extent = Some(value.0);
        self
    }

    /// Override line alignment for these paragraphs.
    #[must_use]
    pub const fn with_alignment(mut self, value: Alignment) -> Self {
        self.alignment = Some(value);
        self
    }

    /// Override the complete low-level JLReq policy profile for these paragraphs.
    #[must_use]
    pub const fn with_style(mut self, value: jlreq_core::Style) -> Self {
        self.style = Some(value);
        self
    }

    /// Override the non-negative first-line indent (字下げ) for these paragraphs.
    ///
    /// # Errors
    ///
    /// [`LayoutError::InvalidOption`] when `value` is not a non-negative 26.6 fixed-point value.
    pub fn with_first_line_indent(mut self, value: f32) -> Result<Self, LayoutError> {
        self.first_line_indent = Some(non_negative(value, OptionKind::FirstLineIndent)?);
        Ok(self)
    }

    /// Override the final-line widow policy for these paragraphs.
    #[must_use]
    pub const fn with_widow(mut self, value: Widow) -> Self {
        self.widow = Some(value);
        self
    }

    /// Override the explicit tab stops for these paragraphs.
    ///
    /// An empty iterator overrides with "no explicit stops", restoring the evenly spaced ladder even when the document-wide options declare stops.
    #[must_use]
    pub fn with_tab_stops<I>(mut self, values: I) -> Self
    where
        I: IntoIterator<Item = TabStop>,
    {
        self.tab_stops = Some(values.into_iter().collect());
        self
    }

    /// Overridden inline length, when set.
    #[must_use]
    pub fn line_extent(&self) -> Option<LineExtent> {
        self.line_extent.map(LineExtent)
    }

    /// Overridden line alignment, when set.
    #[must_use]
    pub const fn alignment(&self) -> Option<Alignment> {
        self.alignment
    }

    /// Overridden low-level JLReq policy profile, when set.
    #[must_use]
    pub const fn style(&self) -> Option<&jlreq_core::Style> {
        self.style.as_ref()
    }

    /// Overridden first-line indent after 26.6 quantization, when set.
    #[must_use]
    pub fn first_line_indent(&self) -> Option<f32> {
        self.first_line_indent.map(crate::units::to_f32)
    }

    /// Overridden final-line widow policy, when set.
    #[must_use]
    pub const fn widow(&self) -> Option<Widow> {
        self.widow
    }

    /// Overridden explicit tab stops, when set.
    #[must_use]
    pub fn tab_stops(&self) -> Option<&[TabStop]> {
        self.tab_stops.as_deref()
    }
}

/// Association and size controls for one ruby annotation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RubyOptions {
    kind: RubyKind,
    runs: Vec<RubyRun>,
    scale: Option<RubyScale>,
}

impl RubyOptions {
    /// Select a ruby kind with automatic associations and the document's scale.
    #[must_use]
    pub const fn new(kind: RubyKind) -> Self {
        Self {
            kind,
            runs: Vec::new(),
            scale: None,
        }
    }

    /// Declare the associations between the base and reading.
    #[must_use]
    pub fn with_runs<I>(mut self, runs: I) -> Self
    where
        I: IntoIterator<Item = RubyRun>,
    {
        self.runs = runs.into_iter().collect();
        self
    }

    /// Override the document's scale for this reading.
    #[must_use]
    pub const fn with_scale(mut self, scale: RubyScale) -> Self {
        self.scale = Some(scale);
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DocumentConstruct {
    Ruby {
        kind: RubyKind,
        base: Range<usize>,
        annotation: String,
        runs: Vec<RubyRun>,
        scale: Option<RubyScale>,
    },
    TateChuYoko(Range<usize>),
    Emphasis {
        range: Range<usize>,
        mark: char,
    },
    Warichu(Range<usize>),
    Furiwake {
        range: Range<usize>,
        columns: u16,
        line_gap: i32,
    },
    Jidori {
        range: Range<usize>,
        cells: u16,
    },
    ReferenceMark {
        range: Range<usize>,
        mark: String,
    },
    Script {
        range: Range<usize>,
        annotation: String,
        position: ScriptPosition,
    },
    Formula(Range<usize>),
}

impl DocumentConstruct {
    pub(crate) fn range(&self) -> Range<usize> {
        match self {
            Self::Ruby { base, .. } => base.clone(),
            Self::TateChuYoko(range)
            | Self::Warichu(range)
            | Self::Formula(range)
            | Self::Emphasis { range, .. }
            | Self::Furiwake { range, .. }
            | Self::Jidori { range, .. }
            | Self::ReferenceMark { range, .. }
            | Self::Script { range, .. } => range.clone(),
        }
    }

    fn view(&self) -> InlineConstruct<'_> {
        match self {
            Self::Ruby {
                kind,
                base,
                annotation,
                runs,
                scale,
            } => InlineConstruct::Ruby {
                kind: *kind,
                base: base.clone(),
                annotation,
                runs,
                scale: *scale,
            },
            Self::TateChuYoko(range) => InlineConstruct::TateChuYoko {
                range: range.clone(),
            },
            Self::Emphasis { range, mark } => InlineConstruct::EmphasisDots {
                range: range.clone(),
                mark: *mark,
            },
            Self::Warichu(range) => InlineConstruct::Warichu {
                range: range.clone(),
            },
            Self::Furiwake {
                range,
                columns,
                line_gap,
            } => InlineConstruct::Furiwake {
                range: range.clone(),
                columns: *columns,
                line_gap: crate::units::to_f32(*line_gap),
            },
            Self::Jidori { range, cells } => InlineConstruct::Jidori {
                range: range.clone(),
                cells: *cells,
            },
            Self::ReferenceMark { range, mark } => InlineConstruct::ReferenceMark {
                range: range.clone(),
                mark,
            },
            Self::Script {
                range,
                annotation,
                position,
            } => InlineConstruct::Script {
                range: range.clone(),
                annotation,
                position: *position,
            },
            Self::Formula(range) => InlineConstruct::Formula {
                range: range.clone(),
            },
        }
    }
}

/// One typed inline construct read back from a [`Document`].
///
/// Values borrow from the document and mirror what the corresponding [`DocumentBuilder`] call accepted, so a document can be inspected,
/// diffed, or serialized by its consumer.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum InlineConstruct<'a> {
    /// Ruby annotation over a base range.
    Ruby {
        /// Relationship between base and annotation.
        kind: RubyKind,
        /// Base UTF-8 range in the document text.
        base: Range<usize>,
        /// Annotation string.
        annotation: &'a str,
        /// Explicit runs; empty when associations are derived automatically.
        runs: &'a [RubyRun],
        /// The size this reading is set at, where this run declared one of its own.
        /// `None` means the document-wide [`crate::LayoutOptions::ruby_scale`] answers.
        scale: Option<RubyScale>,
    },
    /// A range kept horizontal in vertical text (縦中横).
    TateChuYoko {
        /// UTF-8 range in the document text.
        range: Range<usize>,
    },
    /// An emphasis mark repeated alongside every base cluster (圏点).
    EmphasisDots {
        /// UTF-8 range in the document text.
        range: Range<usize>,
        /// The repeated mark.
        mark: char,
    },
    /// An inline cutting note (割注).
    Warichu {
        /// UTF-8 range in the document text.
        range: Range<usize>,
    },
    /// A range distributed over aligned sublines (振分け).
    Furiwake {
        /// UTF-8 range in the document text.
        range: Range<usize>,
        /// Number of sublines.
        columns: u16,
        /// Extra block-axis distance between sublines.
        line_gap: f32,
    },
    /// A range fit into a fixed number of full-em cells (字取り).
    Jidori {
        /// UTF-8 range in the document text.
        range: Range<usize>,
        /// Cell count.
        cells: u16,
    },
    /// An attached reference mark (合印).
    ReferenceMark {
        /// UTF-8 range in the document text.
        range: Range<usize>,
        /// The mark string.
        mark: &'a str,
    },
    /// Attached superscript or subscript text (添え字).
    Script {
        /// UTF-8 range in the document text.
        range: Range<usize>,
        /// Annotation string.
        annotation: &'a str,
        /// Placement side.
        position: ScriptPosition,
    },
    /// A range marked as mathematical content (数式).
    Formula {
        /// UTF-8 range in the document text.
        range: Range<usize>,
    },
}

impl InlineConstruct<'_> {
    /// Document UTF-8 range the construct covers.
    ///
    /// For ruby this is the base range.
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        match self {
            Self::Ruby { base, .. } => base.clone(),
            Self::TateChuYoko { range }
            | Self::EmphasisDots { range, .. }
            | Self::Warichu { range }
            | Self::Furiwake { range, .. }
            | Self::Jidori { range, .. }
            | Self::ReferenceMark { range, .. }
            | Self::Script { range, .. }
            | Self::Formula { range } => range.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BlockRole {
    Body,
    Heading(crate::BlockHeading),
    Spanning(crate::SpanningHeading),
    Inline(crate::InlineHeading),
    Footnote(Anchor),
    Sidenote(Anchor),
    Parallel(Anchor),
    Endnote(crate::Endnote),
}

/// A named paragraph in the original source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentBlock {
    pub(crate) id: String,
    pub(crate) role: BlockRole,
    pub(crate) range: Range<usize>,
}

impl DocumentBlock {
    /// Reservation used when laying out a block heading on pages.
    #[must_use]
    pub const fn heading(&self) -> Option<crate::BlockHeading> {
        match self.role {
            BlockRole::Heading(title) => Some(title),
            BlockRole::Spanning(span) => Some(span.heading()),
            BlockRole::Body
            | BlockRole::Inline(_)
            | BlockRole::Parallel(_)
            | BlockRole::Sidenote(_)
            | BlockRole::Footnote(_)
            | BlockRole::Endnote(_) => None,
        }
    }

    /// The columns reserved for a spanning heading.
    #[must_use]
    pub const fn spanning_heading(&self) -> Option<crate::SpanningHeading> {
        match self.role {
            BlockRole::Spanning(span) => Some(span),
            BlockRole::Body
            | BlockRole::Heading(_)
            | BlockRole::Inline(_)
            | BlockRole::Parallel(_)
            | BlockRole::Sidenote(_)
            | BlockRole::Footnote(_)
            | BlockRole::Endnote(_) => None,
        }
    }

    /// A run-in or cut-in heading sharing the start of the following paragraph.
    #[must_use]
    pub const fn inline_heading(&self) -> Option<crate::InlineHeading> {
        match self.role {
            BlockRole::Inline(title) => Some(title),
            BlockRole::Body
            | BlockRole::Heading(_)
            | BlockRole::Spanning(_)
            | BlockRole::Parallel(_)
            | BlockRole::Sidenote(_)
            | BlockRole::Footnote(_)
            | BlockRole::Endnote(_) => None,
        }
    }

    /// The anchor and line format of an endnote.
    #[must_use]
    pub const fn endnote(&self) -> Option<&crate::Endnote> {
        match &self.role {
            BlockRole::Endnote(note) => Some(note),
            BlockRole::Body
            | BlockRole::Heading(_)
            | BlockRole::Spanning(_)
            | BlockRole::Inline(_)
            | BlockRole::Parallel(_)
            | BlockRole::Sidenote(_)
            | BlockRole::Footnote(_) => None,
        }
    }

    pub(crate) fn margin_note(&self) -> Option<(&Anchor, bool)> {
        self.footnote()
            .map(|anchor| (anchor, false))
            .or_else(|| self.sidenote().map(|anchor| (anchor, true)))
    }

    pub(crate) fn note_anchor(&self) -> Option<&Anchor> {
        self.margin_note()
            .map(|(anchor, _)| anchor)
            .or_else(|| self.parallel_note())
            .or_else(|| self.endnote().map(crate::Endnote::anchor))
    }

    /// The body reference for a note in the separate parallel note area.
    #[must_use]
    pub const fn parallel_note(&self) -> Option<&Anchor> {
        if let BlockRole::Parallel(anchor) = &self.role {
            Some(anchor)
        } else {
            None
        }
    }

    /// The reference in the body for a footnote paragraph.
    #[must_use]
    pub const fn footnote(&self) -> Option<&Anchor> {
        match &self.role {
            BlockRole::Footnote(anchor) => Some(anchor),
            BlockRole::Parallel(_)
            | BlockRole::Sidenote(_)
            | BlockRole::Endnote(_)
            | BlockRole::Body
            | BlockRole::Heading(_)
            | BlockRole::Spanning(_)
            | BlockRole::Inline(_) => None,
        }
    }

    /// The reference in the body for a vertical sidenote.
    #[must_use]
    pub const fn sidenote(&self) -> Option<&Anchor> {
        match &self.role {
            BlockRole::Sidenote(anchor) => Some(anchor),
            BlockRole::Parallel(_)
            | BlockRole::Footnote(_)
            | BlockRole::Endnote(_)
            | BlockRole::Body
            | BlockRole::Heading(_)
            | BlockRole::Spanning(_)
            | BlockRole::Inline(_) => None,
        }
    }

    /// The name used by references to the paragraph.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Original byte offsets excluding the paragraph separator.
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }
}

/// Treat a carriage return followed by a line feed as a single separator.
pub(crate) fn paragraph_ranges(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut chars = text.char_indices();
    let mut start = Some(0_usize);
    std::iter::from_fn(move || {
        let first = start.take()?;
        while let Some((end, ch)) = chars.next() {
            if matches!(ch, '\r' | '\n' | '\u{2028}' | '\u{2029}') {
                if ch == '\r' && chars.as_str().starts_with('\n') {
                    chars.next()?;
                }
                start = Some(chars.offset());
                return Some(first..end);
            }
        }
        Some(first..text.len())
    })
}

const fn invalid_block_range(range: Range<usize>) -> LayoutError {
    LayoutError::invalid_document(
        "document.invalid-block-range",
        Some(range),
        "a block must name one complete paragraph",
    )
}

fn check_name<'a>(
    id: &'a str,
    range: Option<Range<usize>>,
    ids: &mut std::collections::BTreeSet<&'a str>,
) -> Result<(), LayoutError> {
    if !ids.insert(id) {
        return Err(LayoutError::invalid_document(
            "document.duplicate-block-id",
            range,
            "a block name occurs more than once",
        ));
    }
    Ok(())
}

pub(crate) const fn invalid_anchor() -> LayoutError {
    LayoutError::invalid_document(
        "document.invalid-anchor",
        None,
        "an anchor needs the start of a cluster in a named body paragraph",
    )
}

/// The segmenter yields both the initial and the terminal byte positions.
pub(crate) fn grapheme_ranges(source: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    icu_segmenter::GraphemeClusterSegmenter::new()
        .segment_str(source)
        .skip(1)
        .scan(0, |start, end| Some(std::mem::replace(start, end)..end))
}

struct References<'a> {
    names: std::collections::BTreeMap<&'a str, &'a Range<usize>>,
    boundaries: Vec<usize>,
}

impl<'a> References<'a> {
    fn new(text: &str, blocks: &'a [DocumentBlock]) -> Self {
        let names = blocks
            .iter()
            .filter(|block| matches!(block.role, BlockRole::Body))
            .map(|block| (block.id(), &block.range))
            .collect();
        let boundaries = icu_segmenter::GraphemeClusterSegmenter::new()
            .segment_str(text)
            .collect();
        Self { names, boundaries }
    }

    fn validate_notes(&self, blocks: &[DocumentBlock]) -> Result<(), LayoutError> {
        for block in blocks {
            if let Some(anchor) = block.note_anchor() {
                let target = self.resolve(anchor)?;
                if block.endnote().is_some() && target >= block.range.start {
                    return Err(invalid_anchor());
                }
            }
        }
        Ok(())
    }

    fn resolve(&self, anchor: &Anchor) -> Result<usize, LayoutError> {
        let span = self
            .names
            .get(anchor.block_id())
            .ok_or_else(invalid_anchor)?;
        Self::resolve_in(span, &self.boundaries, anchor.offset()).ok_or_else(invalid_anchor)
    }

    fn resolve_in(span: &Range<usize>, boundaries: &[usize], offset: usize) -> Option<usize> {
        span.start
            .checked_add(offset)
            .filter(|byte| span.contains(byte) && boundaries.binary_search(byte).is_ok())
    }

    fn bind<T>(&self, items: Vec<Anchored<T>>) -> Result<Vec<(Anchored<T>, usize)>, LayoutError> {
        items
            .into_iter()
            .map(|item| self.resolve(&item.anchor).map(|offset| (item, offset)))
            .collect()
    }
}

fn validate_blocks(
    text: &str,
    blocks: &mut [DocumentBlock],
    images: &[Anchored<Illustration>],
    tables: &[Anchored<Table>],
) -> Result<(), LayoutError> {
    let mut ids = std::collections::BTreeSet::new();
    for block in blocks.iter() {
        check_name(block.id(), Some(block.range()), &mut ids)?;
    }
    for picture in images {
        check_name(&picture.id, None, &mut ids)?;
    }
    for table in tables {
        check_name(&table.id, None, &mut ids)?;
    }
    blocks.sort_by_key(|block| block.range.start);
    let mut ranges = paragraph_ranges(text);
    for block in blocks {
        if !ranges.any(|range| range == block.range) {
            return Err(invalid_block_range(block.range()));
        }
    }
    Ok(())
}

/// Validated styled text and typed inline constructs.
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub(crate) labels: Option<crate::PageLabels>,
    pub(crate) tables: Vec<(Anchored<Table>, usize)>,
    pub(crate) images: Vec<(Anchored<Illustration>, usize)>,
    pub(crate) blocks: Vec<DocumentBlock>,
    pub(crate) text: String,
    pub(crate) spans: Vec<(Range<usize>, SpanStyle)>,
    pub(crate) paragraph_styles: Vec<(Range<usize>, ParagraphStyle)>,
    pub(crate) constructs: Vec<DocumentConstruct>,
    pub(crate) mandatory_breaks: Vec<usize>,
    pub(crate) discretionary_breaks: Vec<usize>,
    pub(crate) prohibited_breaks: Vec<usize>,
}

impl Document {
    /// Labels requested for printed pages.
    #[must_use]
    pub const fn page_labels(&self) -> Option<&crate::PageLabels> {
        self.labels.as_ref()
    }

    /// Names, references, and measured tables in registration order.
    pub fn tables(&self) -> impl Iterator<Item = (&str, &Anchor, &Table)> {
        self.tables
            .iter()
            .map(|(item, _)| (item.id.as_str(), &item.anchor, &item.item))
    }

    /// Illustration names, references, and dimensions in registration order.
    pub fn illustrations(&self) -> impl Iterator<Item = (&str, &Anchor, Illustration)> {
        self.images
            .iter()
            .map(|(picture, _)| (picture.id.as_str(), &picture.anchor, picture.item))
    }

    pub(crate) fn block_at(&self, offset: usize) -> Option<&DocumentBlock> {
        let index = self
            .blocks
            .partition_point(|block| block.range.start < offset);
        self.blocks
            .get(index)
            .filter(|block| block.range.start == offset)
    }

    /// Named paragraphs in source order.
    #[must_use]
    pub fn blocks(&self) -> &[DocumentBlock] {
        &self.blocks
    }

    /// Original UTF-8 source.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Number of typed inline constructs.
    #[must_use]
    pub const fn construct_count(&self) -> usize {
        self.constructs.len()
    }

    /// Styled spans with their ranges, ascending by start offset.
    pub fn spans(&self) -> impl Iterator<Item = (Range<usize>, &SpanStyle)> {
        self.spans
            .iter()
            .map(|(range, style)| (range.clone(), style))
    }

    /// Paragraph styles with their ranges, ascending by start offset.
    pub fn paragraph_styles(&self) -> impl Iterator<Item = (Range<usize>, &ParagraphStyle)> {
        self.paragraph_styles
            .iter()
            .map(|(range, style)| (range.clone(), style))
    }

    /// Typed inline constructs, ascending by range.
    ///
    /// The iteration order matches the construct ordinals reported by [`crate::AnnotationSource::construct`].
    pub fn constructs(&self) -> impl Iterator<Item = InlineConstruct<'_>> {
        self.constructs.iter().map(DocumentConstruct::view)
    }

    /// One typed inline construct by ordinal, when it exists.
    #[must_use]
    pub fn construct(&self, ordinal: usize) -> Option<InlineConstruct<'_>> {
        self.constructs.get(ordinal).map(DocumentConstruct::view)
    }

    /// Required break offsets, ascending and deduplicated.
    #[must_use]
    pub fn mandatory_breaks(&self) -> &[usize] {
        &self.mandatory_breaks
    }

    /// Author-suggested break offsets, ascending and deduplicated.
    #[must_use]
    pub fn discretionary_breaks(&self) -> &[usize] {
        &self.discretionary_breaks
    }

    /// Removed automatic break opportunities, ascending and deduplicated.
    #[must_use]
    pub fn prohibited_breaks(&self) -> &[usize] {
        &self.prohibited_breaks
    }
}

/// Incrementally builds a [`Document`] while preserving UTF-8 ranges.
#[derive(Debug, Clone)]
pub struct DocumentBuilder {
    labels: Option<crate::PageLabels>,
    tables: Vec<Anchored<Table>>,
    images: Vec<Anchored<Illustration>>,
    blocks: Vec<DocumentBlock>,
    text: String,
    spans: Vec<(Range<usize>, SpanStyle)>,
    paragraph_styles: Vec<(Range<usize>, ParagraphStyle)>,
    constructs: Vec<DocumentConstruct>,
    mandatory_breaks: Vec<usize>,
    discretionary_breaks: Vec<usize>,
    prohibited_breaks: Vec<usize>,
}

impl DocumentBuilder {
    /// Set running heads and numbers for the document.
    pub fn page_labels(&mut self, labels: crate::PageLabels) -> &mut Self {
        self.labels = Some(labels);
        self
    }

    /// Start a document around owned UTF-8 text.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            labels: None,
            images: Vec::new(),
            tables: Vec::new(),
            blocks: Vec::new(),
            spans: Vec::new(),
            paragraph_styles: Vec::new(),
            constructs: Vec::new(),
            mandatory_breaks: Vec::new(),
            discretionary_breaks: Vec::new(),
            prohibited_breaks: Vec::new(),
        }
    }

    /// Anchor a measured table to a body cluster.
    ///
    /// # Errors
    ///
    /// Refuses an empty name.
    /// Building the document checks name uniqueness and reference positions.
    pub fn table(
        &mut self,
        id: impl Into<String>,
        anchor: Anchor,
        item: Table,
    ) -> Result<&mut Self, LayoutError> {
        let id = id.into();
        if id.is_empty() {
            return Err(LayoutError::invalid_document(
                "document.invalid-block-id",
                None,
                "a table needs a nonempty name",
            ));
        }
        self.tables.push(Anchored { id, anchor, item });
        Ok(self)
    }

    /// Anchor a measured picture to a named paragraph.
    ///
    /// # Errors
    ///
    /// Refuses an empty name.
    /// Building the document checks name uniqueness and reference positions.
    pub fn illustration(
        &mut self,
        id: impl Into<String>,
        anchor: Anchor,
        item: Illustration,
    ) -> Result<&mut Self, LayoutError> {
        let id = id.into();
        if id.is_empty() {
            return Err(LayoutError::invalid_document(
                "document.invalid-block-id",
                None,
                "a picture needs a nonempty name",
            ));
        }
        self.images.push(Anchored { id, anchor, item });
        Ok(self)
    }

    /// Name one paragraph by its byte range, excluding the paragraph separator.
    ///
    /// # Errors
    ///
    /// Rejects empty names and empty or invalid UTF-8 ranges.
    /// [`Self::build`] checks name uniqueness and whole paragraph boundaries.
    pub fn paragraph(
        &mut self,
        id: impl Into<String>,
        range: Range<usize>,
    ) -> Result<&mut Self, LayoutError> {
        self.block(DocumentBlock {
            id: id.into(),
            range,
            role: BlockRole::Body,
        })
    }

    /// Name a paragraph and reserve a group of grid lines for it on pages.
    /// Continuous layout keeps the name and flows the text at the requested line measure.
    ///
    /// # Errors
    ///
    /// Applies the same name and range checks as [`Self::paragraph`].
    pub fn heading(
        &mut self,
        id: impl Into<String>,
        range: Range<usize>,
        heading: crate::BlockHeading,
    ) -> Result<&mut Self, LayoutError> {
        self.block(DocumentBlock {
            id: id.into(),
            range,
            role: BlockRole::Heading(heading),
        })
    }

    /// Reserve adjacent columns for a heading on a page grid.
    /// Continuous layout keeps the heading at the paragraph measure.
    ///
    /// # Errors
    ///
    /// Applies the same name and range checks as [`Self::paragraph`].
    pub fn spanning_heading(
        &mut self,
        id: impl Into<String>,
        range: Range<usize>,
        heading: crate::SpanningHeading,
    ) -> Result<&mut Self, LayoutError> {
        self.block(DocumentBlock {
            id: id.into(),
            range,
            role: BlockRole::Spanning(heading),
        })
    }

    /// Place a run-in or cut-in heading beside the following body paragraph on pages.
    /// Continuous layout keeps the two paragraphs separate.
    ///
    /// # Errors
    ///
    /// Applies the same name and range checks as [`Self::paragraph`].
    pub fn inline_heading(
        &mut self,
        id: impl Into<String>,
        range: Range<usize>,
        heading: crate::InlineHeading,
    ) -> Result<&mut Self, LayoutError> {
        self.block(DocumentBlock {
            id: id.into(),
            range,
            role: BlockRole::Inline(heading),
        })
    }

    /// Place a note paragraph in source order after the body paragraph it cites.
    /// Include the note number and its following space in the source range.
    ///
    /// # Errors
    ///
    /// Applies the same name and range checks as [`Self::paragraph`].
    /// [`Self::build`] requires a cluster start in an earlier named body paragraph.
    pub fn endnote(
        &mut self,
        id: impl Into<String>,
        range: Range<usize>,
        note: crate::Endnote,
    ) -> Result<&mut Self, LayoutError> {
        self.block(DocumentBlock {
            id: id.into(),
            range,
            role: BlockRole::Endnote(note),
        })
    }

    /// Identify a horizontal footnote and the body cluster that refers to it.
    /// The target paragraph can follow the note in the source.
    ///
    /// # Errors
    ///
    /// Applies the same name and range checks as [`Self::paragraph`].
    /// [`Self::build`] rejects anchors outside a named body paragraph.
    pub fn footnote(
        &mut self,
        id: impl Into<String>,
        range: Range<usize>,
        anchor: Anchor,
    ) -> Result<&mut Self, LayoutError> {
        self.block(DocumentBlock {
            id: id.into(),
            range,
            role: BlockRole::Footnote(anchor),
        })
    }

    /// Identify a vertical sidenote and the body cluster that refers to it.
    /// The target paragraph can follow the note in the source.
    ///
    /// # Errors
    ///
    /// Applies the same name and range checks as [`Self::paragraph`].
    /// [`Self::build`] rejects anchors outside a named body paragraph.
    pub fn sidenote(
        &mut self,
        id: impl Into<String>,
        range: Range<usize>,
        anchor: Anchor,
    ) -> Result<&mut Self, LayoutError> {
        self.block(DocumentBlock {
            id: id.into(),
            range,
            role: BlockRole::Sidenote(anchor),
        })
    }

    /// Identify a parallel note and the body cluster that refers to it.
    /// The target paragraph can follow the note in the source.
    ///
    /// # Errors
    ///
    /// Applies the same name and range checks as [`Self::paragraph`].
    /// [`Self::build`] rejects anchors outside a named body paragraph.
    pub fn parallel_note(
        &mut self,
        id: impl Into<String>,
        range: Range<usize>,
        anchor: Anchor,
    ) -> Result<&mut Self, LayoutError> {
        self.block(DocumentBlock {
            id: id.into(),
            range,
            role: BlockRole::Parallel(anchor),
        })
    }

    pub(crate) fn block(&mut self, block: DocumentBlock) -> Result<&mut Self, LayoutError> {
        if block.id.is_empty() {
            return Err(LayoutError::invalid_document(
                "document.invalid-block-id",
                Some(block.range),
                "a block needs a nonempty name",
            ));
        }
        if block.range.is_empty() || self.text.get(block.range()).is_none() {
            return Err(invalid_block_range(block.range));
        }
        self.blocks.push(block);
        Ok(self)
    }

    /// Add a non-overlapping span style.
    ///
    /// # Errors
    ///
    /// `document.invalid-span-range` when `range` is empty or outside the text.
    /// The same code refuses a `range` endpoint that is not a character boundary.
    /// `document.overlapping-spans` when `range` overlaps a span already added.
    pub fn span(
        &mut self,
        range: Range<usize>,
        style: SpanStyle,
    ) -> Result<&mut Self, LayoutError> {
        self.validate_non_empty_range(&range, "document.invalid-span-range", SPAN_RANGE_MESSAGE)?;
        let insertion = span_insertion_point(&self.spans, range.start);
        let overlaps_previous = insertion
            .checked_sub(1)
            .and_then(|index| self.spans.get(index))
            .is_some_and(|(other, _)| ranges_overlap(other, &range));
        let overlaps_next = self
            .spans
            .get(insertion)
            .is_some_and(|(other, _)| ranges_overlap(other, &range));
        if overlaps_previous || overlaps_next {
            return Err(LayoutError::invalid_document(
                "document.overlapping-spans",
                Some(range),
                "span styles must not overlap",
            ));
        }
        self.spans.insert(insertion, (range, style));
        Ok(self)
    }

    /// Add a non-overlapping paragraph style over a byte range.
    ///
    /// The overrides apply to every paragraph the range fully contains.
    /// A range that cuts a paragraph in half is rejected at layout with `document.paragraph-style-splits-paragraph`, because half a paragraph cannot take its own measure or alignment.
    ///
    /// # Errors
    ///
    /// `document.invalid-paragraph-style-range` when `range` is empty or outside the text.
    /// The same code refuses a `range` endpoint that is not a character boundary.
    /// `document.overlapping-paragraph-styles` when `range` overlaps one already added.
    pub fn paragraph_style(
        &mut self,
        range: Range<usize>,
        style: ParagraphStyle,
    ) -> Result<&mut Self, LayoutError> {
        self.validate_non_empty_range(
            &range,
            "document.invalid-paragraph-style-range",
            "a paragraph-style range must be non-empty, inside the text, and on character boundaries",
        )?;
        let insertion = paragraph_style_insertion_point(&self.paragraph_styles, range.start);
        let overlaps_previous = insertion
            .checked_sub(1)
            .and_then(|index| self.paragraph_styles.get(index))
            .is_some_and(|(other, _)| ranges_overlap(other, &range));
        let overlaps_next = self
            .paragraph_styles
            .get(insertion)
            .is_some_and(|(other, _)| ranges_overlap(other, &range));
        if overlaps_previous || overlaps_next {
            return Err(LayoutError::invalid_document(
                "document.overlapping-paragraph-styles",
                Some(range),
                "paragraph styles must not overlap",
            ));
        }
        self.paragraph_styles.insert(insertion, (range, style));
        Ok(self)
    }

    /// Require a break at a UTF-8 boundary inside a paragraph.
    /// Layout preserves this boundary when shaping would otherwise form a ligature.
    /// A position inside one grapheme cluster is refused at layout with `document.invalid-break`.
    ///
    /// # Errors
    ///
    /// `document.invalid-break` when `offset` is not a character boundary inside the text.
    pub fn mandatory_break(&mut self, offset: usize) -> Result<&mut Self, LayoutError> {
        self.validate_offset(offset, "document.invalid-break")?;
        self.mandatory_breaks.push(offset);
        Ok(self)
    }

    /// Offer a penalized break candidate at a UTF-8 boundary.
    ///
    /// A discretionary candidate is never required and carries a cost when taken, so it works in both directions: it adds a candidate at a boundary the automatic rules did not offer (where JLReq legality permits one), and it discourages — without prohibiting — a break the automatic rules did offer.
    /// JLReq legality still governs either way; a position the classification forbids (such as inside a Latin word) stays unbreakable.
    ///
    /// # Errors
    ///
    /// `document.invalid-break` when `offset` is not a character boundary inside the text.
    pub fn discretionary_break(&mut self, offset: usize) -> Result<&mut Self, LayoutError> {
        self.validate_offset(offset, "document.invalid-break")?;
        self.discretionary_breaks.push(offset);
        Ok(self)
    }

    /// Remove an otherwise automatic UAX #14 opportunity.
    ///
    /// # Errors
    ///
    /// `document.invalid-break` when `offset` is not a character boundary inside the text.
    pub fn prohibit_break(&mut self, offset: usize) -> Result<&mut Self, LayoutError> {
        self.validate_offset(offset, "document.invalid-break")?;
        self.prohibited_breaks.push(offset);
        Ok(self)
    }

    /// Add ruby with explicit or automatically derived associations.
    ///
    /// # Errors
    ///
    /// `document.invalid-construct-range` when `base` is empty or outside the text.
    /// The same code refuses a `base` endpoint that is not a character boundary.
    /// `document.empty-ruby-annotation` when `annotation` holds no character.
    pub fn ruby(
        &mut self,
        base: Range<usize>,
        annotation: impl Into<String>,
        options: RubyOptions,
    ) -> Result<&mut Self, LayoutError> {
        self.validate_non_empty_range(
            &base,
            "document.invalid-construct-range",
            CONSTRUCT_RANGE_MESSAGE,
        )?;
        let annotation = annotation.into();
        if annotation.is_empty() {
            return Err(LayoutError::invalid_document(
                "document.empty-ruby-annotation",
                Some(base),
                "a ruby annotation must contain at least one character",
            ));
        }
        self.constructs.push(DocumentConstruct::Ruby {
            kind: options.kind,
            base,
            annotation,
            runs: options.runs,
            scale: options.scale,
        });
        Ok(self)
    }

    /// Add automatically associated group ruby.
    ///
    /// # Errors
    ///
    /// The errors of [`ruby`](Self::ruby) with this construct's kind.
    pub fn group_ruby(
        &mut self,
        base: Range<usize>,
        annotation: impl Into<String>,
    ) -> Result<&mut Self, LayoutError> {
        self.ruby(base, annotation, RubyOptions::new(RubyKind::Group))
    }

    fn add_ruby_readings<I, S>(
        &mut self,
        base: Range<usize>,
        kind: RubyKind,
        readings: I,
    ) -> Result<&mut Self, LayoutError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let Some(text) = self.text.get(base.clone()).filter(|s| !s.is_empty()) else {
            return Err(LayoutError::invalid_document(
                "document.invalid-construct-range",
                Some(base),
                CONSTRUCT_RANGE_MESSAGE,
            ));
        };
        let wrong_count = || {
            LayoutError::invalid_document(
                "document.ruby-reading-count",
                Some(base.clone()),
                "each base grapheme needs one reading",
            )
        };
        let mut readings = readings.into_iter();
        let mut annotation = String::new();
        let mut runs = Vec::new();
        for range in grapheme_ranges(text) {
            let span = crate::engine::document_bytes(&range, base.start)?;
            let reading = readings.next().ok_or_else(wrong_count)?;
            let reading = reading.as_ref();
            if reading.is_empty() {
                return Err(LayoutError::invalid_document(
                    "document.empty-ruby-annotation",
                    Some(span),
                    "a ruby annotation must contain at least one character",
                ));
            }
            let start = annotation.len();
            annotation.push_str(reading);
            runs.push(RubyRun::new(span, start..annotation.len()));
        }
        if readings.next().is_some() {
            return Err(wrong_count());
        }
        if runs.len() > 1 {
            let mut graphemes = grapheme_ranges(&annotation);
            for run in runs.iter().skip(1) {
                let start = run.annotation().start;
                if !graphemes.any(|grapheme| grapheme.start == start) {
                    return Err(LayoutError::invalid_document(
                        "document.invalid-ruby-run",
                        Some(run.base()),
                        "each reading must start on a grapheme boundary in the joined annotation",
                    ));
                }
            }
        }
        self.ruby(base, annotation, RubyOptions::new(kind).with_runs(runs))
    }

    /// Add mono ruby with one reading per base grapheme.
    ///
    /// A reading may contain more than one grapheme.
    /// For example, pass `["かん", "じ"]` for `漢字`.
    ///
    /// # Errors
    ///
    /// An invalid base range returns `document.invalid-construct-range`.
    /// An empty reading returns `document.empty-ruby-annotation`.
    /// A missing or extra reading returns `document.ruby-reading-count`.
    /// A reading that starts inside the preceding grapheme returns `document.invalid-ruby-run`.
    pub fn mono_ruby<I, S>(
        &mut self,
        base: Range<usize>,
        readings: I,
    ) -> Result<&mut Self, LayoutError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.add_ruby_readings(base, RubyKind::Mono, readings)
    }

    /// Add jukugo ruby with one reading per base grapheme.
    ///
    /// Each reading forms a run, so a line can break between the base graphemes.
    ///
    /// # Errors
    ///
    /// An invalid base range returns `document.invalid-construct-range`.
    /// An empty reading returns `document.empty-ruby-annotation`.
    /// A missing or extra reading returns `document.ruby-reading-count`.
    /// A reading that starts inside the preceding grapheme returns `document.invalid-ruby-run`.
    pub fn jukugo_ruby<I, S>(
        &mut self,
        base: Range<usize>,
        readings: I,
    ) -> Result<&mut Self, LayoutError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.add_ruby_readings(base, RubyKind::Jukugo, readings)
    }

    /// Keep a range horizontal in vertical text.
    ///
    /// # Errors
    ///
    /// `document.invalid-construct-range` when `range` is empty or outside the text.
    /// The same code refuses a `range` endpoint that is not a character boundary.
    pub fn tate_chu_yoko(&mut self, range: Range<usize>) -> Result<&mut Self, LayoutError> {
        self.push_range_construct(range, DocumentConstruct::TateChuYoko)
    }

    /// Repeat an emphasis mark alongside every base cluster.
    ///
    /// # Errors
    ///
    /// `document.invalid-construct-range` when `range` is empty or outside the text.
    /// The same code refuses a `range` endpoint that is not a character boundary.
    pub fn emphasis_dots(
        &mut self,
        range: Range<usize>,
        mark: char,
    ) -> Result<&mut Self, LayoutError> {
        self.validate_non_empty_range(
            &range,
            "document.invalid-construct-range",
            CONSTRUCT_RANGE_MESSAGE,
        )?;
        self.constructs
            .push(DocumentConstruct::Emphasis { range, mark });
        Ok(self)
    }

    /// Add an inline cutting note (割注).
    ///
    /// The note is indivisible unless you say otherwise.
    /// Automatic break opportunities are suppressed inside the note's range, so a note too long for the measure stays on one line and reports `layout.overfull` rather than wrapping into it.
    ///
    /// JLReq §3.4.3 does allow a long note to straddle main lines, and this is how you ask for it: put a [`discretionary_break`](Self::discretionary_break) at the cluster boundary the note may split at.
    /// Layout then balances each resulting segment on its own, keeps the opening and closing brackets with the outer segments, and emits every shaped cluster exactly once.
    /// Several breaks offer several places to split; the line search picks among them.
    ///
    /// The reason it is not automatic is that a split inside a note is a typographic decision about that note — §3.4.3 states the case with two figures and no rule — and the facade has no basis for making it.
    /// See `docs/decisions/stacked-structure-geometry.md`.
    ///
    /// # Errors
    ///
    /// `document.invalid-construct-range` when `range` is empty or outside the text.
    /// The same code refuses a `range` endpoint that is not a character boundary.
    pub fn warichu(&mut self, range: Range<usize>) -> Result<&mut Self, LayoutError> {
        self.push_range_construct(range, DocumentConstruct::Warichu)
    }

    /// Distribute a range over aligned sublines (振分け).
    ///
    /// Layout balances shaped clusters across the requested columns and assigns the remainder to the first columns.
    /// A [`mandatory_break`](Self::mandatory_break) or [`discretionary_break`](Self::discretionary_break) strictly inside the range disables balancing for that range alone.
    /// A mandatory break separates shaping runs, whereas a discretionary break preserves shaping across the split.
    /// An explicit split count other than `columns - 1` produces `input.furiwake-split-count`.
    /// Automatic balancing needs at least one cluster per column and every synthesized split to be a legal break point (a split cannot fall inside an indivisible nested construct); outside those bounds, supply the splits explicitly.
    ///
    /// # Errors
    ///
    /// `document.invalid-construct-range` when `range` is empty or outside the text.
    /// The same code refuses a `range` endpoint that is not a character boundary.
    /// `document.invalid-furiwake-columns` when `columns` is below two.
    /// [`LayoutError::InvalidOption`] when `line_gap` is negative or unrepresentable in 26.6.
    pub fn furiwake(
        &mut self,
        range: Range<usize>,
        columns: u16,
        line_gap: f32,
    ) -> Result<&mut Self, LayoutError> {
        self.validate_non_empty_range(
            &range,
            "document.invalid-construct-range",
            CONSTRUCT_RANGE_MESSAGE,
        )?;
        if columns < MIN_FURIWAKE_COLUMNS {
            return Err(LayoutError::invalid_document(
                "document.invalid-furiwake-columns",
                Some(range),
                "furiwake requires at least two columns",
            ));
        }
        let line_gap = non_negative(line_gap, OptionKind::ConstructGeometry)?;
        self.furiwake_in_units(range, columns, line_gap)
    }

    /// The same construct from a gap already in 26.6 units.
    ///
    /// `replay` reads the integer the crate holds rather than the decimal a caller passed, and the public `furiwake` above is this with that decimal validated first.
    pub(crate) fn furiwake_in_units(
        &mut self,
        range: Range<usize>,
        columns: u16,
        line_gap: i32,
    ) -> Result<&mut Self, LayoutError> {
        self.validate_non_empty_range(
            &range,
            "document.invalid-construct-range",
            CONSTRUCT_RANGE_MESSAGE,
        )?;
        if columns < MIN_FURIWAKE_COLUMNS {
            return Err(LayoutError::invalid_document(
                "document.invalid-furiwake-columns",
                Some(range),
                "furiwake requires at least two columns",
            ));
        }
        self.constructs.push(DocumentConstruct::Furiwake {
            range,
            columns,
            line_gap,
        });
        Ok(self)
    }

    /// Fit a range in a fixed number of full-em cells (字取り).
    ///
    /// # Errors
    ///
    /// `document.invalid-construct-range` when `range` is empty or outside the text.
    /// The same code refuses a `range` endpoint that is not a character boundary.
    /// `document.invalid-jidori-cells` when `cells` is zero.
    pub fn jidori(&mut self, range: Range<usize>, cells: u16) -> Result<&mut Self, LayoutError> {
        self.validate_non_empty_range(
            &range,
            "document.invalid-construct-range",
            CONSTRUCT_RANGE_MESSAGE,
        )?;
        if cells == 0 {
            return Err(LayoutError::invalid_document(
                "document.invalid-jidori-cells",
                Some(range),
                "jidori requires at least one cell",
            ));
        }
        self.constructs
            .push(DocumentConstruct::Jidori { range, cells });
        Ok(self)
    }

    /// Attach an automatically shaped reference mark (合印).
    ///
    /// # Errors
    ///
    /// `document.invalid-construct-range` when `range` is empty or outside the text.
    /// The same code refuses a `range` endpoint that is not a character boundary.
    /// `document.empty-reference-mark` when `mark` holds no character.
    pub fn reference_mark(
        &mut self,
        range: Range<usize>,
        mark: impl Into<String>,
    ) -> Result<&mut Self, LayoutError> {
        self.validate_non_empty_range(
            &range,
            "document.invalid-construct-range",
            CONSTRUCT_RANGE_MESSAGE,
        )?;
        let mark = mark.into();
        if mark.is_empty() {
            return Err(LayoutError::invalid_document(
                "document.empty-reference-mark",
                Some(range),
                "a reference mark must contain at least one character",
            ));
        }
        self.constructs
            .push(DocumentConstruct::ReferenceMark { range, mark });
        Ok(self)
    }

    /// Attach automatically shaped superscript or subscript text.
    ///
    /// # Errors
    ///
    /// `document.invalid-construct-range` when `range` is empty or outside the text.
    /// The same code refuses a `range` endpoint that is not a character boundary.
    /// `document.empty-script-annotation` when `annotation` holds no character.
    pub fn script(
        &mut self,
        range: Range<usize>,
        annotation: impl Into<String>,
        position: ScriptPosition,
    ) -> Result<&mut Self, LayoutError> {
        self.validate_non_empty_range(
            &range,
            "document.invalid-construct-range",
            CONSTRUCT_RANGE_MESSAGE,
        )?;
        let annotation = annotation.into();
        if annotation.is_empty() {
            return Err(LayoutError::invalid_document(
                "document.empty-script-annotation",
                Some(range),
                "a script annotation must contain at least one character",
            ));
        }
        self.constructs.push(DocumentConstruct::Script {
            range,
            annotation,
            position,
        });
        Ok(self)
    }

    /// Mark a pre-existing range as mathematical content.
    ///
    /// # Errors
    ///
    /// `document.invalid-construct-range` when `range` is empty or outside the text.
    /// The same code refuses a `range` endpoint that is not a character boundary.
    pub fn formula(&mut self, range: Range<usize>) -> Result<&mut Self, LayoutError> {
        self.push_range_construct(range, DocumentConstruct::Formula)
    }

    /// Validate cross-field relationships and build a document from the current content.
    ///
    /// The builder keeps its content, so a further change and a further call build the next document.
    ///
    /// # Errors
    ///
    /// `document.conflicting-break` when one offset is both a requested and a prohibited break.
    /// Explicit ruby runs answer three further codes.
    /// `document.group-ruby-run-count` when group ruby carries more than one explicit run.
    /// `document.invalid-ruby-run` when a run does not advance on character boundaries.
    /// `document.incomplete-ruby-runs` when the runs stop short of the base or annotation end.
    pub fn build(&self) -> Result<Document, LayoutError> {
        self.clone().finish()
    }

    /// Build the document out of the content itself, without a copy.
    pub(crate) fn finish(mut self) -> Result<Document, LayoutError> {
        validate_blocks(&self.text, &mut self.blocks, &self.images, &self.tables)?;
        let (images, tables) = if self.images.is_empty()
            && self.tables.is_empty()
            && self.blocks.iter().all(|b| b.note_anchor().is_none())
        {
            (Vec::new(), Vec::new())
        } else {
            let refs = References::new(&self.text, &self.blocks);
            refs.validate_notes(&self.blocks)?;
            (refs.bind(self.images)?, refs.bind(self.tables)?)
        };
        self.spans.sort_by_key(|(range, _)| range.start);
        self.paragraph_styles.sort_by_key(|(range, _)| range.start);
        self.constructs.sort_by_key(|construct| {
            let range = construct.range();
            (range.start, range.end)
        });
        self.mandatory_breaks.sort_unstable();
        self.mandatory_breaks.dedup();
        self.discretionary_breaks.sort_unstable();
        self.discretionary_breaks.dedup();
        self.prohibited_breaks.sort_unstable();
        self.prohibited_breaks.dedup();
        if let Some(offset) = self
            .mandatory_breaks
            .iter()
            .chain(self.discretionary_breaks.iter())
            .find(|offset| self.prohibited_breaks.binary_search(offset).is_ok())
        {
            return Err(LayoutError::invalid_document(
                "document.conflicting-break",
                Some(*offset..*offset),
                "an offset cannot be both a requested and a prohibited break",
            ));
        }
        for construct in &self.constructs {
            if let DocumentConstruct::Ruby {
                kind,
                base,
                annotation,
                runs,
                ..
            } = construct
            {
                validate_ruby_runs(
                    &self.text,
                    base,
                    annotation,
                    RubyRunInput { kind: *kind, runs },
                )?;
            }
        }
        Ok(Document {
            labels: self.labels,
            images,
            tables,
            blocks: self.blocks,
            text: self.text,
            spans: self.spans,
            paragraph_styles: self.paragraph_styles,
            constructs: self.constructs,
            mandatory_breaks: self.mandatory_breaks,
            discretionary_breaks: self.discretionary_breaks,
            prohibited_breaks: self.prohibited_breaks,
        })
    }

    fn validate_non_empty_range(
        &self,
        range: &Range<usize>,
        code: &'static str,
        message: &'static str,
    ) -> Result<(), LayoutError> {
        if range.start >= range.end
            || range.end > self.text.len()
            || !self.text.is_char_boundary(range.start)
            || !self.text.is_char_boundary(range.end)
        {
            return Err(LayoutError::invalid_document(
                code,
                Some(range.clone()),
                message,
            ));
        }
        Ok(())
    }

    fn validate_offset(&self, offset: usize, code: &'static str) -> Result<(), LayoutError> {
        if offset == 0 || offset >= self.text.len() || !self.text.is_char_boundary(offset) {
            return Err(LayoutError::invalid_document(
                code,
                Some(offset..offset),
                "a break offset must be a character boundary strictly inside the text",
            ));
        }
        Ok(())
    }

    fn push_range_construct(
        &mut self,
        range: Range<usize>,
        constructor: fn(Range<usize>) -> DocumentConstruct,
    ) -> Result<&mut Self, LayoutError> {
        self.validate_non_empty_range(
            &range,
            "document.invalid-construct-range",
            CONSTRUCT_RANGE_MESSAGE,
        )?;
        self.constructs.push(constructor(range));
        Ok(self)
    }
}

fn span_insertion_point(spans: &[(Range<usize>, SpanStyle)], start: usize) -> usize {
    spans.partition_point(|(other, _)| other.start < start)
}

fn paragraph_style_insertion_point(
    styles: &[(Range<usize>, ParagraphStyle)],
    start: usize,
) -> usize {
    styles.partition_point(|(other, _)| other.start < start)
}

#[derive(Clone, Copy)]
struct RubyRunInput<'a> {
    kind: RubyKind,
    runs: &'a [RubyRun],
}

fn validate_ruby_runs(
    text: &str,
    base: &Range<usize>,
    annotation: &str,
    input: RubyRunInput<'_>,
) -> Result<(), LayoutError> {
    let RubyRunInput { kind, runs } = input;
    if runs.is_empty() {
        return Ok(());
    }
    if kind == RubyKind::Group && runs.len() != 1 {
        return Err(LayoutError::invalid_document(
            "document.group-ruby-run-count",
            Some(base.clone()),
            "group ruby accepts exactly one explicit run",
        ));
    }
    let mut base_cursor = base.start;
    let mut annotation_cursor = 0;
    for run in runs {
        let (covered, reading) = (run.base(), run.annotation());
        if covered.start != base_cursor
            || covered.end > base.end
            || covered.start >= covered.end
            || !text.is_char_boundary(covered.start)
            || !text.is_char_boundary(covered.end)
            || reading.start != annotation_cursor
            || reading.end > annotation.len()
            || reading.start >= reading.end
            || !annotation.is_char_boundary(reading.start)
            || !annotation.is_char_boundary(reading.end)
        {
            return Err(LayoutError::invalid_document(
                "document.invalid-ruby-run",
                Some(covered),
                "ruby runs must advance through the base and annotation on character boundaries",
            ));
        }
        base_cursor = covered.end;
        annotation_cursor = reading.end;
    }
    if base_cursor != base.end || annotation_cursor != annotation.len() {
        return Err(LayoutError::invalid_document(
            "document.incomplete-ruby-runs",
            Some(base.clone()),
            "explicit ruby runs must cover the whole base and annotation",
        ));
    }
    Ok(())
}

const fn ranges_overlap(left: &Range<usize>, right: &Range<usize>) -> bool {
    left.start < right.end && right.start < left.end
}

#[cfg(test)]
mod tests {
    use std::ops::Range;

    use super::{
        DocumentBuilder, FontSize, FontStyle, FontVariation, InlineConstruct, OpenTypeFeature,
        ParagraphStyle, RubyKind, RubyRun, RubyRunInput, ScriptPosition, SpanStyle, TextRole,
        paragraph_style_insertion_point, ranges_overlap, span_insertion_point, validate_ruby_runs,
    };
    use crate::{FontSlant, OpenTypeTag};

    #[test]
    fn ruby_runs_follow_graphemes_after_a_paragraph_break() {
        let mut builder = DocumentBuilder::new("前\nか\u{3099}く");
        builder
            .add_ruby_readings(4..13, RubyKind::Mono, ["が", "く"])
            .unwrap();
        let expected = [RubyRun::new(4..10, 0..3), RubyRun::new(10..13, 3..6)];
        assert!(matches!(
            builder.build().unwrap().construct(0),
            Some(InlineConstruct::Ruby { annotation: "がく", runs, .. }) if runs == expected
        ));
    }

    #[test]
    fn paragraph_ranges_account_for_every_short_source() {
        for value in 0..=u16::MAX {
            let bytes = value.to_be_bytes();
            let Ok(text) = std::str::from_utf8(&bytes) else {
                continue;
            };
            let mut actual = super::paragraph_ranges(text);
            let mut start = 0_usize;
            for piece in text.split(['\r', '\n']) {
                let end = start + piece.len();
                assert_eq!(actual.next(), Some(start..end), "{text:?}");
                start = end + 1;
                if text == "\r\n" {
                    break;
                }
            }
            if text == "\r\n" {
                assert_eq!(actual.next(), Some(2..2));
            }
            assert!(actual.next().is_none());
        }
    }

    fn ruby_error(
        text: &str,
        base: Range<usize>,
        annotation: &str,
        input: RubyRunInput<'_>,
    ) -> &'static str {
        validate_ruby_runs(text, &base, annotation, input)
            .expect_err("the run must be rejected")
            .code()
    }

    #[test]
    fn span_style_builders_preserve_every_supplied_value_and_language_boundary() {
        let feature = OpenTypeFeature::new(OpenTypeTag::try_new("liga").unwrap(), 0);
        let variation =
            FontVariation::try_new(OpenTypeTag::try_new("wght").unwrap(), 525.0).unwrap();
        let font_style = FontStyle::new(525, 90, FontSlant::Italic);
        let size = FontSize::try_new(17.25).unwrap();
        let style = SpanStyle::plain()
            .with_family("first")
            .with_family("second")
            .with_font_style(font_style)
            .with_font_size(size)
            .with_language("ja-Latn-JP")
            .unwrap()
            .with_feature(feature)
            .with_variation(variation)
            .with_role(TextRole::Formula);

        assert_eq!(style.families(), ["first", "second"]);
        assert_eq!(style.font_style(), font_style);
        assert_eq!(style.font_size(), Some(size));
        assert_eq!(style.language(), Some("ja-Latn-JP"));
        assert_eq!(style.features(), [feature]);
        assert_eq!(style.variations(), [variation]);
        assert_eq!(style.role(), TextRole::Formula);

        let replaced = style
            .with_families(["third"])
            .with_features([feature, feature])
            .with_variations([variation, variation]);
        assert_eq!(replaced.families(), ["third"]);
        assert_eq!(replaced.features(), [feature, feature]);
        assert_eq!(replaced.variations(), [variation, variation]);
        let cleared = replaced
            .with_families(Vec::<String>::new())
            .with_features([])
            .with_variations([]);
        assert_eq!(cleared.families(), Vec::<String>::new());
        assert_eq!(cleared.features(), []);
        assert_eq!(cleared.variations(), []);
    }

    #[test]
    fn language_tags_reject_invalid_boundaries() {
        SpanStyle::plain().with_language("a".repeat(63)).unwrap();
        SpanStyle::plain()
            .with_language("a".repeat(64))
            .unwrap_err();
        SpanStyle::plain()
            .with_language("a".repeat(65))
            .unwrap_err();
        SpanStyle::plain().with_language("").unwrap_err();
        SpanStyle::plain().with_language("ja_JP").unwrap_err();
    }

    #[test]
    fn plain_spans_have_no_authored_overrides() {
        let defaults = SpanStyle::plain();
        assert_eq!(defaults.families(), Vec::<String>::new());
        assert_eq!(defaults.font_size(), None);
        assert_eq!(defaults.language(), None);
        assert_eq!(defaults.features(), []);
        assert_eq!(defaults.variations(), []);
        assert_eq!(defaults.role(), TextRole::Text);
    }
    #[test]
    fn documents_read_back_spans_and_breaks() {
        let text = "漢字12 注記 割注 振分け 字取り * H2O x+y";
        let mut builder = DocumentBuilder::new(text);
        builder
            .span(0..6, SpanStyle::plain().with_family("Main"))
            .unwrap();
        builder.group_ruby(0..6, "かんじ").unwrap();
        builder.tate_chu_yoko(6..8).unwrap();
        builder.emphasis_dots(9..15, '・').unwrap();
        builder.warichu(16..22).unwrap();
        builder.furiwake(23..32, 2, 1.5).unwrap();
        builder.jidori(33..42, 4).unwrap();
        builder.reference_mark(43..44, "※").unwrap();
        builder
            .script(45..48, "2", ScriptPosition::Subscript)
            .unwrap();
        builder.formula(49..52).unwrap();
        builder.mandatory_break(26).unwrap();
        builder.prohibit_break(3).unwrap();
        let document = builder.build().unwrap();

        assert_eq!(document.text(), text);
        assert_eq!(document.mandatory_breaks(), [26]);
        assert_eq!(document.prohibited_breaks(), [3]);

        let spans: Vec<_> = document.spans().collect();
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].0, 0..6);
        assert_eq!(spans[0].1.families(), ["Main"]);
    }

    #[test]
    fn documents_read_back_ruby_and_lane_constructs() {
        let text = "漢字12 注記 割注 振分け 字取り * H2O x+y";
        let mut builder = DocumentBuilder::new(text);
        builder
            .span(0..6, SpanStyle::plain().with_family("Main"))
            .unwrap();
        builder.group_ruby(0..6, "かんじ").unwrap();
        builder.tate_chu_yoko(6..8).unwrap();
        builder.emphasis_dots(9..15, '・').unwrap();
        builder.warichu(16..22).unwrap();
        builder.furiwake(23..32, 2, 1.5).unwrap();
        builder.jidori(33..42, 4).unwrap();
        builder.reference_mark(43..44, "※").unwrap();
        builder
            .script(45..48, "2", ScriptPosition::Subscript)
            .unwrap();
        builder.formula(49..52).unwrap();
        builder.mandatory_break(26).unwrap();
        builder.prohibit_break(3).unwrap();
        let document = builder.build().unwrap();
        assert_eq!(document.construct_count(), 9);
        let constructs: Vec<_> = document.constructs().collect();
        assert_eq!(constructs.len(), 9);
        assert_eq!(
            constructs[0],
            InlineConstruct::Ruby {
                kind: RubyKind::Group,
                base: 0..6,
                annotation: "かんじ",
                runs: &[],
                scale: None,
            }
        );
        assert_eq!(constructs[1], InlineConstruct::TateChuYoko { range: 6..8 });
        assert_eq!(
            constructs[2],
            InlineConstruct::EmphasisDots {
                range: 9..15,
                mark: '・',
            }
        );
        assert_eq!(constructs[3], InlineConstruct::Warichu { range: 16..22 });
        assert_eq!(
            constructs[4],
            InlineConstruct::Furiwake {
                range: 23..32,
                columns: 2,
                line_gap: 1.5,
            }
        );
    }

    #[test]
    fn documents_read_back_marks_scripts_and_construct_ranges() {
        let text = "漢字12 注記 割注 振分け 字取り * H2O x+y";
        let mut builder = DocumentBuilder::new(text);
        builder
            .span(0..6, SpanStyle::plain().with_family("Main"))
            .unwrap();
        builder.group_ruby(0..6, "かんじ").unwrap();
        builder.tate_chu_yoko(6..8).unwrap();
        builder.emphasis_dots(9..15, '・').unwrap();
        builder.warichu(16..22).unwrap();
        builder.furiwake(23..32, 2, 1.5).unwrap();
        builder.jidori(33..42, 4).unwrap();
        builder.reference_mark(43..44, "※").unwrap();
        builder
            .script(45..48, "2", ScriptPosition::Subscript)
            .unwrap();
        builder.formula(49..52).unwrap();
        builder.mandatory_break(26).unwrap();
        builder.prohibit_break(3).unwrap();
        let document = builder.build().unwrap();
        let constructs: Vec<_> = document.constructs().collect();
        assert_eq!(
            constructs[5],
            InlineConstruct::Jidori {
                range: 33..42,
                cells: 4,
            }
        );
        assert_eq!(
            constructs[6],
            InlineConstruct::ReferenceMark {
                range: 43..44,
                mark: "※",
            }
        );
        assert_eq!(
            constructs[7],
            InlineConstruct::Script {
                range: 45..48,
                annotation: "2",
                position: ScriptPosition::Subscript,
            }
        );
        assert_eq!(constructs[8], InlineConstruct::Formula { range: 49..52 });

        for (ordinal, construct) in document.constructs().enumerate() {
            assert_eq!(document.construct(ordinal), Some(construct.clone()));
            let range = construct.range();
            assert!(range.start < range.end);
            assert!(range.end <= text.len());
        }
        assert_eq!(document.construct(9), None);
        assert_eq!(constructs[0].range(), 0..6);
        assert_eq!(constructs[8].range(), 49..52);
    }
    #[test]
    fn ruby_run_validation_reports_each_malformed_component() {
        let complete = vec![RubyRun::new(0..2, 0..2), RubyRun::new(2..4, 2..4)];
        validate_ruby_runs(
            "abcd",
            &(0..4),
            "wxyz",
            RubyRunInput {
                kind: RubyKind::Mono,
                runs: &complete,
            },
        )
        .unwrap();
        assert_eq!(
            ruby_error(
                "abcd",
                0..4,
                "wxyz",
                RubyRunInput {
                    kind: RubyKind::Group,
                    runs: &complete
                }
            ),
            "document.group-ruby-run-count"
        );

        let invalid_cases = [
            ("abc", 0..2, "x", RubyRun::new(1..2, 0..1)),
            ("abc", 0..2, "x", RubyRun::new(0..3, 0..1)),
            ("abc", 0..2, "xy", RubyRun::new(0..0, 0..1)),
            ("éA", 1..3, "x", RubyRun::new(1..3, 0..1)),
            ("éA", 0..1, "x", RubyRun::new(0..1, 0..1)),
            ("ab", 0..2, "xy", RubyRun::new(0..2, 1..2)),
            ("ab", 0..2, "xy", RubyRun::new(0..2, 0..3)),
            ("ab", 0..2, "xy", RubyRun::new(0..2, 0..0)),
            ("ab", 0..2, "éA", RubyRun::new(0..2, 1..3)),
            ("ab", 0..2, "éA", RubyRun::new(0..2, 0..1)),
        ];
        for (text, base, annotation, run) in invalid_cases {
            assert_eq!(
                ruby_error(
                    text,
                    base,
                    annotation,
                    RubyRunInput {
                        kind: RubyKind::Mono,
                        runs: &[run]
                    }
                ),
                "document.invalid-ruby-run"
            );
        }

        assert_eq!(
            ruby_error(
                "abcd",
                0..4,
                "x",
                RubyRunInput {
                    kind: RubyKind::Mono,
                    runs: &[RubyRun::new(0..2, 0..1)]
                },
            ),
            "document.incomplete-ruby-runs"
        );
        assert_eq!(
            ruby_error(
                "ab",
                0..2,
                "xy",
                RubyRunInput {
                    kind: RubyKind::Mono,
                    runs: &[RubyRun::new(0..2, 0..1)]
                },
            ),
            "document.incomplete-ruby-runs"
        );
    }

    #[test]
    fn overlap_uses_half_open_range_edges() {
        assert!(ranges_overlap(&(0..2), &(1..3)));
        assert!(!ranges_overlap(&(0..1), &(1..2)));
        assert!(!ranges_overlap(&(1..2), &(0..1)));
    }

    #[test]
    fn span_insertion_uses_the_lower_bound_for_every_ordering_case() {
        let spans = [(1..2, SpanStyle::plain()), (3..4, SpanStyle::plain())];
        assert_eq!(span_insertion_point(&spans, 0), 0);
        assert_eq!(span_insertion_point(&spans, 2), 1);
        assert_eq!(span_insertion_point(&spans, 3), 1);
        assert_eq!(span_insertion_point(&spans, 5), 2);
    }

    #[test]
    fn paragraph_style_insertion_uses_the_lower_bound_for_every_ordering_case() {
        let styles = [
            (1..2, ParagraphStyle::default()),
            (3..4, ParagraphStyle::default()),
        ];
        assert_eq!(paragraph_style_insertion_point(&styles, 0), 0);
        assert_eq!(paragraph_style_insertion_point(&styles, 1), 0);
        assert_eq!(paragraph_style_insertion_point(&styles, 2), 1);
        assert_eq!(paragraph_style_insertion_point(&styles, 3), 1);
        assert_eq!(paragraph_style_insertion_point(&styles, 4), 2);
        assert_eq!(paragraph_style_insertion_point(&styles, 5), 2);
        assert_eq!(paragraph_style_insertion_point(&[], 0), 0);
    }

    #[test]
    fn paragraph_style_overlap_is_detected_against_both_neighbors() {
        let text = "0123456789";

        for candidate in [3..5, 5..6, 6..8, 4..7] {
            let mut builder = DocumentBuilder::new(text);
            builder
                .paragraph_style(0..1, ParagraphStyle::new())
                .unwrap();
            builder
                .paragraph_style(4..7, ParagraphStyle::new())
                .unwrap();
            builder
                .paragraph_style(8..10, ParagraphStyle::new())
                .unwrap();
            assert_eq!(
                builder
                    .paragraph_style(candidate.clone(), ParagraphStyle::new())
                    .expect_err("the candidate overlaps the middle style")
                    .code(),
                "document.overlapping-paragraph-styles",
                "candidate {candidate:?}"
            );
        }

        let mut builder = DocumentBuilder::new(text);
        builder
            .paragraph_style(4..6, ParagraphStyle::new())
            .unwrap();
        builder
            .paragraph_style(6..8, ParagraphStyle::new())
            .unwrap();
        builder
            .paragraph_style(2..4, ParagraphStyle::new())
            .unwrap();
        let document = builder.build().unwrap();
        assert_eq!(
            document
                .paragraph_styles()
                .map(|(range, _)| range)
                .collect::<Vec<_>>(),
            [2..4, 4..6, 6..8]
        );
    }
}
