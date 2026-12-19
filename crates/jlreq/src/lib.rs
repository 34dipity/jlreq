// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

#![cfg_attr(docsrs, feature(doc_cfg))]
#![doc = include_str!("../README.md")]
#![deny(
    clippy::default_numeric_fallback,
    clippy::integer_division,
    clippy::modulo_arithmetic,
    clippy::print_stderr,
    clippy::print_stdout
)]

macro_rules! test_unit_variants {
    ($visibility:vis const $name:ident = [$first:ident $(, $rest:ident)* $(,)?]) => {
        test_unit_variants!($visibility const $name:
            { [stringify!($first), $(stringify!($rest)),*].len() } = [$first $(, $rest)*]);
    };
    ($visibility:vis const $name:ident: $count:tt = [$first:ident $(, $rest:ident)* $(,)?]) => {
        #[cfg(test)]
        $visibility const $name: [Self; $count] = {
            match Self::$first {
                Self::$first $(| Self::$rest)* => {},
            }
            [Self::$first, $(Self::$rest),*]
        };
    };
}

/// Dependency-free `no_std + alloc` composition API for already-shaped text.
pub use jlreq_core as core;
/// The 23 JLReq 2020 policy alternatives, as the typed values [`StyleBuilder`] takes.
///
/// [`Style`] is the knob and this module is its vocabulary, so choosing anything other than the default reading needs no second crate in `Cargo.toml`:
/// `jlreq::style::KinsokuLevel` is the same type as `jlreq_core::style::KinsokuLevel`.
pub use jlreq_core::style;
pub use jlreq_core::{
    BlockExtent, BlockHeading, HeadingStart, IllustrationPosition, IllustrationSide, InlineExtent,
    InlineHeading, LabelPosition, ParallelNoteEdge, SpanningHeading, Style, StyleBuilder,
    StyleError, TrimSide,
};

mod document;
mod engine;
mod error;
mod flow;
mod font;
mod generated {
    pub(crate) mod ideograph;
}
mod options;
mod pages;
pub mod replay;
mod result;
mod sfnt;
pub mod trace;
mod units;
pub mod verify;

pub use document::{
    Anchor, Document, DocumentBlock, DocumentBuilder, Illustration, InlineConstruct, MetricsFrame,
    ParagraphStyle, PlacedIllustration, RubyKind, RubyOptions, RubyRun, ScriptPosition, SpanStyle,
    Table, TableFragment, TextRole,
};
pub use engine::{LayoutContext, LayoutEngine};
pub use error::{LayoutError, OptionKind, Resource};
pub use flow::{Flow, Region, RegionPlan, RegionPlanBuilder};
pub use font::{
    FontFaceOptions, FontId, FontLibrary, FontMetrics, FontResource, FontSlant, FontStyle,
    FontSynthesis,
};
pub use options::{
    Alignment, BaseDirection, FontVariation, GlyphScale, LayoutOptions, OpenTypeFeature,
    OpenTypeTag, ResourceLimits, RubyScale, TabAlignment, TabStop, Widow, WritingMode,
};
pub use pages::{
    Endnote, FootnoteFragment, NoteFragment, Page, PageColumn, PageFormat, PageLabel, PageLabels,
    ParallelNoteArea, Spread,
};
pub use result::{
    Affinity, AnnotationSource, Diagnostic, DiagnosticSeverity, GlyphPlacement, GlyphTransform,
    HitTest, Point, Rect, TextLayout, TextLine, Trim,
};

/// A continuous or paginated layout with original document ranges.
pub type DocumentLayout = TextLayout;

/// Shape and lay out plain UTF-8 text with a fresh engine.
///
/// Use [`LayoutEngine`] when processing repeatedly so font and shaper caches are reused.
///
/// # Errors
///
/// The errors of [`LayoutEngine::layout`], which this calls with a fresh engine.
pub fn layout(
    text: &str,
    fonts: &FontLibrary,
    options: LayoutOptions,
) -> Result<TextLayout, LayoutError> {
    LayoutEngine::new().layout(text, fonts, options)
}

/// Shape and lay out a typed document with a fresh engine.
///
/// # Errors
///
/// The errors of [`LayoutEngine::layout_document`], from the fresh engine this builds.
pub fn layout_document(
    document: &Document,
    fonts: &FontLibrary,
    options: LayoutOptions,
) -> Result<DocumentLayout, LayoutError> {
    LayoutEngine::new().layout_document(document, fonts, options)
}
