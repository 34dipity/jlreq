// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use core::fmt;
use std::ops::Range;

pub(crate) const fn page_overflow() -> LayoutError {
    LayoutError::invalid_document(
        "document.page-coordinate-overflow",
        None,
        "a placed cell exceeds the coordinate range",
    )
}

/// A validated option whose value was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum OptionKind {
    /// Available inline length.
    LineExtent,
    /// Size of a character.
    FontSize,
    /// Extra distance between lines.
    LineGap,
    /// Extra distance between columns.
    ColumnGap,
    /// Dimensions of a physical page.
    PageFormat,
    /// OpenType variation coordinate.
    Variation,
    /// Language tag.
    Language,
    /// Tab interval.
    TabWidth,
    /// A four-byte OpenType tag.
    Tag,
    /// A physical point coordinate.
    Point,
    /// A first-line indent.
    FirstLineIndent,
    /// An explicit tab-stop position.
    TabStop,
    /// A ruby size, as a fraction of the base em.
    RubyScale,
    /// A narrowed or flattened character, as fractions of the declared size.
    GlyphScale,
    /// The synthetic skew angle a system font match requires, which a renderer can draw only strictly inside a right angle either way (`docs/decisions/synthetic-skew.md`).
    SyntheticSkew,
    /// The inline extent of an illustration.
    IllustrationInline,
    /// The block extent of an illustration.
    IllustrationBlock,
    /// The gap between an illustration and the text that wraps around it.
    IllustrationGap,
    /// The inline extent of a table.
    TableInline,
    /// The data rows of a table.
    TableRows,
    /// The depths of the caption lines.
    TableCaption,
    /// The depths of the header rows.
    TableHeader,
    /// The gap after the anchor line of a table.
    TableGap,
    /// The gap between parallel notes.
    ParallelNoteGap,
    /// The distance from parallel notes to the main text.
    ParallelClearance,
    /// The gap between lines in a furiwake.
    FuriwakeLineGap,
    /// The block extent of a region.
    RegionExtent,
    /// The gap between a page label and the grid.
    LabelGap,
}

impl OptionKind {
    const fn code(self) -> &'static str {
        match self {
            Self::LineExtent => "option.line-extent",
            Self::FontSize => "option.font-size",
            Self::LineGap => "option.line-gap",
            Self::ColumnGap => "option.column-gap",
            Self::PageFormat => "option.page-format",
            Self::Variation => "option.variation",
            Self::Language => "option.language",
            Self::TabWidth => "option.tab-width",
            Self::Tag => "option.tag",
            Self::Point => "option.point",
            Self::FirstLineIndent => "option.first-line-indent",
            Self::TabStop => "option.tab-stop",
            Self::RubyScale => "option.ruby-scale",
            Self::GlyphScale => "option.glyph-scale",
            Self::SyntheticSkew => "option.synthetic-skew",
            Self::IllustrationInline => "option.illustration-inline",
            Self::IllustrationBlock => "option.illustration-block",
            Self::IllustrationGap => "option.illustration-gap",
            Self::TableInline => "option.table-inline",
            Self::TableRows => "option.table-rows",
            Self::TableCaption => "option.table-caption",
            Self::TableHeader => "option.table-header",
            Self::TableGap => "option.table-gap",
            Self::ParallelNoteGap => "option.parallel-note-gap",
            Self::ParallelClearance => "option.parallel-clearance",
            Self::FuriwakeLineGap => "option.furiwake-line-gap",
            Self::RegionExtent => "option.region-extent",
            Self::LabelGap => "option.label-gap",
        }
    }
}

/// A finite resource bounded by [`crate::ResourceLimits`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Resource {
    /// UTF-8 input bytes.
    InputBytes,
    /// Font resources made available to one layout.
    Fonts,
    /// Bytes across all registered fonts.
    FontBytes,
    /// Paragraphs in the input.
    Paragraphs,
    /// Shaping runs.
    Runs,
    /// Produced glyphs.
    Glyphs,
    /// Typed inline constructs.
    Constructs,
    /// Work charged by the deterministic core composer.
    CoreOperations,
}

/// Why high-level layout could not produce a complete result.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum LayoutError {
    /// Font bytes or a TTC face index were invalid.
    InvalidFont {
        /// Index requested from a single font or collection.
        face_index: u32,
    },
    /// No font was registered.
    NoFonts,
    /// An option did not satisfy its public invariant.
    InvalidOption {
        /// The rejected option.
        option: OptionKind,
        /// Stable explanatory text.
        message: &'static str,
    },
    /// A UTF-8 range or typed document relationship was invalid.
    InvalidDocument {
        /// Stable machine-readable code.
        code: &'static str,
        /// Responsible source range, when applicable.
        range: Option<Range<usize>>,
        /// Stable explanatory text.
        message: &'static str,
    },
    /// A font registration, identifier, or system-family request could not be satisfied.
    InvalidFontRequest {
        /// Stable machine-readable code.
        code: &'static str,
        /// Stable explanatory text.
        message: &'static str,
    },
    /// A declared resource maximum was exceeded.
    ResourceLimit {
        /// Resource that stopped processing.
        resource: Resource,
        /// Configured inclusive limit.
        limit: usize,
        /// Required or observed amount.
        observed: usize,
    },
    /// The shaper ran out of room for a run, either before or while it shaped the text.
    ShapingBufferReservation {
        /// Unicode codepoints requested for the shaping run.
        requested_codepoints: usize,
    },
    /// A replay bundle was not the shape `jlreq.replay/1` states.
    InvalidReplay {
        /// Stable machine-readable code.
        code: &'static str,
        /// Stable explanatory text.
        message: &'static str,
    },
    /// A composition policy could not be assembled from its published names.
    InvalidStyle(jlreq_core::StyleError),
    /// Validated high-level data could not be represented by the core input model.
    CoreInput(jlreq_core::InputError),
    /// The deterministic core composer exhausted a declared budget.
    CoreComposition(jlreq_core::ComposeError),
}

impl LayoutError {
    pub(crate) const fn invalid_font(face_index: u32) -> Self {
        Self::InvalidFont { face_index }
    }

    pub(crate) const fn invalid_option(option: OptionKind, message: &'static str) -> Self {
        Self::InvalidOption { option, message }
    }

    pub(crate) const fn invalid_document(
        code: &'static str,
        range: Option<Range<usize>>,
        message: &'static str,
    ) -> Self {
        Self::InvalidDocument {
            code,
            range,
            message,
        }
    }

    pub(crate) const fn invalid_replay(code: &'static str, message: &'static str) -> Self {
        Self::InvalidReplay { code, message }
    }

    pub(crate) const fn invalid_font_request(code: &'static str, message: &'static str) -> Self {
        Self::InvalidFontRequest { code, message }
    }

    pub(crate) const fn resource(resource: Resource, limit: usize, observed: usize) -> Self {
        Self::ResourceLimit {
            resource,
            limit,
            observed,
        }
    }

    /// Stable machine-readable error code.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::InvalidFont { .. } => "font.invalid",
            Self::NoFonts => "font.none-registered",
            Self::InvalidOption { option, .. } => option.code(),
            Self::InvalidDocument { code, .. }
            | Self::InvalidFontRequest { code, .. }
            | Self::InvalidReplay { code, .. } => code,
            Self::InvalidStyle(error) => error.code(),
            Self::ResourceLimit { resource, .. } => match resource {
                Resource::InputBytes => "limit.input-bytes",
                Resource::Fonts => "limit.fonts",
                Resource::FontBytes => "limit.font-bytes",
                Resource::Paragraphs => "limit.paragraphs",
                Resource::Runs => "limit.runs",
                Resource::Glyphs => "limit.glyphs",
                Resource::Constructs => "limit.constructs",
                Resource::CoreOperations => "limit.core-operations",
            },
            Self::ShapingBufferReservation { .. } => "shaping.buffer-reservation",
            Self::CoreInput(error) => error.code().as_str(),
            Self::CoreComposition(error) => error.code(),
        }
    }

    /// Responsible UTF-8 byte range, when one input range caused the error.
    #[must_use]
    pub fn range(&self) -> Option<Range<usize>> {
        match self {
            Self::InvalidDocument { range, .. } => range.clone(),
            Self::CoreInput(error) => error.range(),
            Self::InvalidFont { .. }
            | Self::NoFonts
            | Self::InvalidOption { .. }
            | Self::InvalidFontRequest { .. }
            | Self::ResourceLimit { .. }
            | Self::ShapingBufferReservation { .. }
            | Self::InvalidReplay { .. }
            | Self::InvalidStyle(_)
            | Self::CoreComposition(_) => None,
        }
    }

    /// Stable explanatory text, when the variant carries one.
    ///
    /// The text is intended for people; programs should match on [`code`](Self::code) instead.
    #[must_use]
    pub const fn message(&self) -> Option<&'static str> {
        match self {
            Self::InvalidOption { message, .. }
            | Self::InvalidDocument { message, .. }
            | Self::InvalidFontRequest { message, .. }
            | Self::InvalidReplay { message, .. } => Some(message),
            Self::InvalidStyle(error) => Some(error.message()),
            Self::CoreInput(error) => Some(error.message()),
            Self::CoreComposition(error) => Some(error.message()),
            Self::InvalidFont { .. }
            | Self::NoFonts
            | Self::ResourceLimit { .. }
            | Self::ShapingBufferReservation { .. } => None,
        }
    }
}

impl fmt::Display for LayoutError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidFont { face_index } => {
                write!(
                    formatter,
                    "invalid font data or TTC face index {face_index}"
                )
            },
            Self::NoFonts => formatter.write_str("no fonts are registered"),
            Self::InvalidOption { option, message } => {
                write!(formatter, "invalid {option:?}: {message}")
            },
            Self::InvalidDocument {
                code,
                range,
                message,
            } => {
                if let Some(range) = range {
                    write!(
                        formatter,
                        "{message} at bytes {}..{} ({code})",
                        range.start, range.end
                    )
                } else {
                    write!(formatter, "{message} ({code})")
                }
            },
            Self::InvalidFontRequest { code, message } | Self::InvalidReplay { code, message } => {
                write!(formatter, "{message} ({code})")
            },
            Self::InvalidStyle(error) => formatter.write_str(error.message()),
            Self::ResourceLimit {
                resource,
                limit,
                observed,
            } => write!(
                formatter,
                "{resource:?} limit exceeded: limit {limit}, observed {observed}"
            ),
            Self::ShapingBufferReservation {
                requested_codepoints,
            } => write!(
                formatter,
                "shaper ran out of room: requested codepoints {requested_codepoints}"
            ),
            Self::CoreInput(error) => error.fmt(formatter),
            Self::CoreComposition(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for LayoutError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidStyle(error) => Some(error),
            Self::CoreInput(error) => Some(error),
            Self::CoreComposition(error) => Some(error),
            Self::InvalidFont { .. }
            | Self::NoFonts
            | Self::InvalidOption { .. }
            | Self::InvalidDocument { .. }
            | Self::InvalidFontRequest { .. }
            | Self::ResourceLimit { .. }
            | Self::ShapingBufferReservation { .. }
            | Self::InvalidReplay { .. } => None,
        }
    }
}

impl From<jlreq_core::StyleError> for LayoutError {
    fn from(error: jlreq_core::StyleError) -> Self {
        Self::InvalidStyle(error)
    }
}

impl From<jlreq_core::InputError> for LayoutError {
    fn from(value: jlreq_core::InputError) -> Self {
        Self::CoreInput(value)
    }
}

impl From<jlreq_core::ComposeError> for LayoutError {
    fn from(value: jlreq_core::ComposeError) -> Self {
        Self::CoreComposition(value)
    }
}

#[cfg(test)]
mod tests {
    use super::{LayoutError, OptionKind};
    use std::error::Error as _;

    fn core_input_error() -> jlreq_core::InputError {
        jlreq_core::ShapedText::new(
            "é",
            jlreq_core::Size::square(64).unwrap(),
            jlreq_core::Frame::FullEm,
            [jlreq_core::Cluster::new(
                1..2,
                jlreq_core::InlineExtent::from_units(64),
            )],
        )
        .expect_err("the cluster starts inside a UTF-8 scalar")
    }

    fn core_compose_error() -> jlreq_core::ComposeError {
        let shaped = jlreq_core::ShapedText::new(
            "A",
            jlreq_core::Size::square(64).unwrap(),
            jlreq_core::Frame::FullEm,
            [jlreq_core::Cluster::new(
                0..1,
                jlreq_core::InlineExtent::from_units(64),
            )],
        )
        .unwrap();
        let paragraph =
            jlreq_core::Paragraph::builder(shaped, jlreq_core::InlineExtent::from_units(64))
                .build()
                .unwrap();
        jlreq_core::Composer::with_limits(
            jlreq_core::CompositionLimits::default().with_max_clusters(0),
        )
        .compose(&paragraph, &jlreq_core::Style::default())
        .expect_err("one cluster exceeds a zero cluster budget")
    }

    #[test]
    fn each_option_has_a_distinct_code() {
        let kinds = [
            OptionKind::LineExtent,
            OptionKind::FontSize,
            OptionKind::LineGap,
            OptionKind::ColumnGap,
            OptionKind::PageFormat,
            OptionKind::Variation,
            OptionKind::Language,
            OptionKind::TabWidth,
            OptionKind::Tag,
            OptionKind::Point,
            OptionKind::FirstLineIndent,
            OptionKind::TabStop,
            OptionKind::RubyScale,
            OptionKind::GlyphScale,
            OptionKind::SyntheticSkew,
            OptionKind::RegionExtent,
            OptionKind::LabelGap,
            OptionKind::ParallelNoteGap,
            OptionKind::ParallelClearance,
            OptionKind::FuriwakeLineGap,
            OptionKind::TableInline,
            OptionKind::TableRows,
            OptionKind::TableHeader,
            OptionKind::TableCaption,
            OptionKind::TableGap,
            OptionKind::IllustrationInline,
            OptionKind::IllustrationBlock,
            OptionKind::IllustrationGap,
        ];
        let codes = kinds.map(|kind| {
            match kind {
                OptionKind::LineExtent
                | OptionKind::FontSize
                | OptionKind::LineGap
                | OptionKind::ColumnGap
                | OptionKind::PageFormat
                | OptionKind::Variation
                | OptionKind::Language
                | OptionKind::TabWidth
                | OptionKind::Tag
                | OptionKind::Point
                | OptionKind::FirstLineIndent
                | OptionKind::TabStop
                | OptionKind::RubyScale
                | OptionKind::GlyphScale
                | OptionKind::SyntheticSkew
                | OptionKind::RegionExtent
                | OptionKind::LabelGap
                | OptionKind::ParallelNoteGap
                | OptionKind::ParallelClearance
                | OptionKind::FuriwakeLineGap
                | OptionKind::TableInline
                | OptionKind::TableRows
                | OptionKind::TableHeader
                | OptionKind::TableCaption
                | OptionKind::TableGap
                | OptionKind::IllustrationInline
                | OptionKind::IllustrationBlock
                | OptionKind::IllustrationGap => {},
            }
            LayoutError::invalid_option(kind, "refused").code()
        });
        assert_eq!(std::collections::BTreeSet::from(codes).len(), kinds.len());
    }

    #[test]
    fn an_invalid_style_retains_the_original_error() {
        let cause = jlreq_core::Style::builder()
            .answer("classification.no-such-question", "anything")
            .unwrap_err();
        let error = LayoutError::from(cause);
        let source = error
            .source()
            .and_then(|source| source.downcast_ref::<jlreq_core::StyleError>());
        assert_eq!(source, Some(&cause));
    }

    #[test]
    fn ranges_and_error_sources_are_preserved_for_every_wrapped_error() {
        let document = LayoutError::invalid_document(
            "document.invalid-span-range",
            Some(2..5),
            "a span range must be valid",
        );
        assert_eq!(document.range(), Some(2..5));
        assert!(document.source().is_none());

        let input = LayoutError::from(core_input_error());
        assert_eq!(input.range(), Some(1..2));
        assert!(input.source().is_some());

        let composition = LayoutError::from(core_compose_error());
        assert_eq!(composition.range(), None);
        assert!(composition.source().is_some());

        assert_eq!(LayoutError::NoFonts.range(), None);
        assert!(LayoutError::NoFonts.source().is_none());
    }

    #[test]
    fn document_and_font_errors_display_their_code_range_and_explanation() {
        let ranged = LayoutError::invalid_document(
            "document.invalid-span-range",
            Some(2..5),
            "a span range must be valid",
        );
        assert_eq!(ranged.message(), Some("a span range must be valid"));
        assert_eq!(
            ranged.to_string(),
            "a span range must be valid at bytes 2..5 (document.invalid-span-range)"
        );

        let unranged = LayoutError::invalid_document(
            "document.conflicting-break",
            None,
            "an offset cannot conflict",
        );
        assert_eq!(
            unranged.to_string(),
            "an offset cannot conflict (document.conflicting-break)"
        );

        let font = LayoutError::invalid_font_request("font.unknown-id", "the id is foreign");
        assert_eq!(font.code(), "font.unknown-id");
        assert_eq!(font.range(), None);
        assert_eq!(font.message(), Some("the id is foreign"));
        assert!(font.source().is_none());
        assert_eq!(font.to_string(), "the id is foreign (font.unknown-id)");
    }

    #[test]
    fn option_and_core_errors_display_their_explanations() {
        let option = LayoutError::invalid_option(OptionKind::Point, "value must be finite");
        assert_eq!(option.message(), Some("value must be finite"));
        assert_eq!(option.to_string(), "invalid Point: value must be finite");
        assert_eq!(
            LayoutError::invalid_option(OptionKind::Tag, "four bytes").to_string(),
            "invalid Tag: four bytes"
        );

        assert_eq!(
            LayoutError::from(core_input_error()).message(),
            Some(core_input_error().message())
        );
        assert_eq!(LayoutError::NoFonts.message(), None);
        assert_eq!(
            LayoutError::from(core_compose_error()).message(),
            Some("cluster limit exceeded")
        );
        assert_eq!(LayoutError::invalid_font(3).message(), None);
    }
}
