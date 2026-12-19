// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Japanese line composition for already-shaped text.
//!
//! `jlreq-core` owns Japanese spacing, line selection, inline constructs, and physical placement.
//! Font loading, shaping, Unicode line segmentation, bidi resolution, and rendering stay with the caller.
//! Every input position is a UTF-8 byte offset.
//!
//! ```
//! use jlreq_core::{Break, Cluster, Frame, InlineExtent, Paragraph, ShapedText, Size, Style};
//!
//! let source = "日本語組版";
//! let clusters = source.char_indices().map(|(start, ch)| {
//!     let end = start + ch.len_utf8();
//!     Cluster::new(start..end, InlineExtent::from_units(1_000))
//! });
//! let text = ShapedText::new(source, Size::square(1_000)?, Frame::FullEm, clusters)?;
//! let paragraph = Paragraph::builder(text, InlineExtent::from_units(4_000))
//!     .breaks(source.char_indices().skip(1).map(|(at, _)| Break::allowed(at)))
//!     .build()?;
//! let layout = jlreq_core::compose(&paragraph, &Style::book_2020())
//!     .expect("small paragraph is within the default resource limits");
//!
//! assert_eq!(layout.lines().len(), 2);
//! # Ok::<(), jlreq_core::InputError>(())
//! ```

#![no_std]
#![forbid(
    clippy::allow_attributes,
    clippy::default_numeric_fallback,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::float_arithmetic,
    clippy::float_cmp,
    clippy::indexing_slicing,
    clippy::integer_division,
    clippy::modulo_arithmetic,
    clippy::print_stderr,
    clippy::print_stdout,
    clippy::string_slice,
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core
)]

extern crate alloc;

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

mod arith;
/// Axis-specific geometry.
pub mod axis;
mod construct;
mod generated;
mod index;
mod layout;
mod limits;
mod model;
mod normalize;
mod paragraph;
mod pipeline;
mod region;
mod spec;
pub mod style;
pub mod trace;
pub mod verify;

pub use axis::{
    Axis, Block, BlockExtent, BlockOffset, ExactBlockExtent, ExactExtent, Extent, Inline,
    InlineExtent, InlineOffset, Offset, PagePoint,
};
pub use construct::{Construct, Ruby, RubyKind, RubyRun, ScriptPosition};
pub use layout::{
    Attachment, ClusterPlacement, CoordinateTransform, Diagnostic, Layout, Line, PlacementOrigin,
    Severity, Trim, TrimSide,
};
pub use limits::{ComposeError, CompositionLimits, CompositionResource, InvariantId};
pub use model::{
    Cluster, ClusterRole, Frame, InputError, InputErrorCode, ShapedText, Size, WritingMode,
};
pub use paragraph::{Alignment, Break, Paragraph, ParagraphBuilder, TabAlignment, TabStop, Widow};
pub use pipeline::Composer;
pub use region::{
    BlockHeading, DividableTable, Endnote, Flow, FlowLine, FootnoteLine, FootnotePlacement,
    HeadingStart, IllustratedRow, Illustration, IllustrationPosition, IllustrationSide,
    InlineHeading, LabelPosition, PageCursor, PageElement, PageElementKind, PageError, PageGrid,
    PageLabelPositions, PageLabels, PageLayout, PagePlan, PagePosition, ParallelNoteArea,
    ParallelNoteEdge, ParallelNoteLine, PlacedElement, Region, RegionPlan, RegionPlanBuilder,
    SpanningHeading, TableFragment, UnplacedElement, WrappedIllustration, flow,
};
pub use style::{Style, StyleBuilder, StyleError};

/// The stable specification identifier implemented by this release line.
pub const SPECIFICATION: &str = "jlreq-2020-08-11+unicode-17.0.0";

/// Compose one validated paragraph with a fresh scratch allocator.
///
/// Use Composer when composing repeatedly so its temporary buffers can be reused.
///
/// # Errors
///
/// [`ComposeError::ResourceLimit`] when the paragraph exceeds a [`CompositionLimits`] maximum.
/// [`ComposeError::Invariant`] when an internal invariant fails.
pub fn compose(paragraph: &Paragraph, style: &Style) -> Result<Layout, ComposeError> {
    Composer::new().compose(paragraph, style)
}

/// Compose one validated paragraph and record why it came out that way.
///
/// The answer is the answer [`compose`] gives.
/// See [`trace`] for what is recorded and for why the recording is outside the compatibility contract the result carries.
///
/// # Errors
///
/// [`ComposeError::ResourceLimit`] when the paragraph exceeds a [`CompositionLimits`] maximum.
/// [`ComposeError::Invariant`] when an internal invariant fails.
pub fn compose_traced(
    paragraph: &Paragraph,
    style: &Style,
    trace: &mut trace::Trace,
) -> Result<Layout, ComposeError> {
    Composer::new().compose_traced(paragraph, style, trace)
}

#[cfg(test)]
mod tests {
    //! Errors that preserve the failed check in the core fixtures.

    use alloc::string::String;

    #[derive(Debug)]
    pub(crate) enum FixtureError {
        Input(crate::InputError),
        Compose(crate::ComposeError),
        Style(crate::style::StyleError),
        Missing(&'static str),
        Difference(String),
    }

    impl core::fmt::Display for FixtureError {
        fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            match self {
                Self::Input(error) => error.fmt(formatter),
                Self::Compose(error) => error.fmt(formatter),
                Self::Style(error) => error.fmt(formatter),
                Self::Missing(message) => formatter.write_str(message),
                Self::Difference(message) => formatter.write_str(message),
            }
        }
    }

    impl core::error::Error for FixtureError {
        fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
            match self {
                Self::Input(error) => Some(error),
                Self::Compose(error) => Some(error),
                Self::Style(error) => Some(error),
                Self::Missing(_) | Self::Difference(_) => None,
            }
        }
    }

    impl From<crate::InputError> for FixtureError {
        fn from(error: crate::InputError) -> Self {
            Self::Input(error)
        }
    }

    impl From<crate::ComposeError> for FixtureError {
        fn from(error: crate::ComposeError) -> Self {
            Self::Compose(error)
        }
    }

    impl From<crate::style::StyleError> for FixtureError {
        fn from(error: crate::style::StyleError) -> Self {
            Self::Style(error)
        }
    }

    impl From<&'static str> for FixtureError {
        fn from(message: &'static str) -> Self {
            Self::Missing(message)
        }
    }

    impl From<String> for FixtureError {
        fn from(message: String) -> Self {
            Self::Difference(message)
        }
    }
}
