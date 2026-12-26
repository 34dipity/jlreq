// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use alloc::{string::String, vec::Vec};
use core::ops::Range;

use crate::axis::{BlockExtent, InlineExtent};

/// A stable input-error code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum InputErrorCode {
    /// An empty construct.
    EmptyConstruct,
    /// An invalid group-ruby run count.
    GroupRubyRunCount,
    /// Incomplete ruby runs.
    IncompleteRubyRuns,
    /// An invalid ruby annotation run.
    InvalidRubyAnnotationRun,
    /// An invalid ruby base run.
    InvalidRubyBaseRun,
    /// Ruby without runs.
    RubyWithoutRuns,
    /// An invalid size.
    InvalidSize,
    /// A cluster covering multiple keys.
    ClusterCoversMultipleKeys,
    /// A cluster outside the source.
    ClusterOutOfRange,
    /// An invalid UTF-8 boundary.
    InvalidUtf8Boundary,
    /// A negative advance.
    NegativeAdvance,
    /// Overlapping clusters.
    OverlappingClusters,
    /// Uncovered text.
    UncoveredText,
    /// A break inside a construct.
    BreakInsideConstruct,
    /// A break splitting a cluster.
    BreakSplitsCluster,
    /// A construct outside the source.
    ConstructOutOfRange,
    /// A construct splitting a cluster.
    ConstructSplitsCluster,
    /// Crossing constructs.
    CrossingConstructs,
    /// A duplicate break.
    DuplicateBreak,
    /// A duplicate tab stop.
    DuplicateTabStop,
    /// An empty furiwake subline.
    FuriwakeEmptySubline,
    /// An invalid furiwake split count.
    FuriwakeSplitCount,
    /// Insufficient tab stops.
    InsufficientTabStops,
    /// An invalid furiwake column count.
    InvalidFuriwakeColumns,
    /// An invalid furiwake line gap.
    InvalidFuriwakeLineGap,
    /// An invalid indent.
    InvalidIndent,
    /// An invalid jidori cell count.
    InvalidJidoriCells,
    /// An invalid line extent.
    InvalidLineExtent,
    /// An invalid tab stop.
    InvalidTabStop,
    /// An invalid mono-ruby run shape.
    MonoRubyRunShape,
    /// A ruby run splitting a cluster.
    RubyRunSplitsCluster,
    /// A tab stop outside the line.
    TabStopOutsideLine,
    /// An invalid region count.
    InvalidRegionCount,
    /// An invalid region extent.
    InvalidRegionExtent,
    /// An invalid region gap.
    InvalidRegionGap,
}

impl InputErrorCode {
    /// Return the stable wire value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::EmptyConstruct => "input.empty-construct",
            Self::GroupRubyRunCount => "input.group-ruby-run-count",
            Self::IncompleteRubyRuns => "input.incomplete-ruby-runs",
            Self::InvalidRubyAnnotationRun => "input.invalid-ruby-annotation-run",
            Self::InvalidRubyBaseRun => "input.invalid-ruby-base-run",
            Self::RubyWithoutRuns => "input.ruby-without-runs",
            Self::InvalidSize => "input.invalid-size",
            Self::ClusterCoversMultipleKeys => "input.cluster-covers-multiple-keys",
            Self::ClusterOutOfRange => "input.cluster-out-of-range",
            Self::InvalidUtf8Boundary => "input.invalid-utf8-boundary",
            Self::NegativeAdvance => "input.negative-advance",
            Self::OverlappingClusters => "input.overlapping-clusters",
            Self::UncoveredText => "input.uncovered-text",
            Self::BreakInsideConstruct => "input.break-inside-construct",
            Self::BreakSplitsCluster => "input.break-splits-cluster",
            Self::ConstructOutOfRange => "input.construct-out-of-range",
            Self::ConstructSplitsCluster => "input.construct-splits-cluster",
            Self::CrossingConstructs => "input.crossing-constructs",
            Self::DuplicateBreak => "input.duplicate-break",
            Self::DuplicateTabStop => "input.duplicate-tab-stop",
            Self::FuriwakeEmptySubline => "input.furiwake-empty-subline",
            Self::FuriwakeSplitCount => "input.furiwake-split-count",
            Self::InsufficientTabStops => "input.insufficient-tab-stops",
            Self::InvalidFuriwakeColumns => "input.invalid-furiwake-columns",
            Self::InvalidFuriwakeLineGap => "input.invalid-furiwake-line-gap",
            Self::InvalidIndent => "input.invalid-indent",
            Self::InvalidJidoriCells => "input.invalid-jidori-cells",
            Self::InvalidLineExtent => "input.invalid-line-extent",
            Self::InvalidTabStop => "input.invalid-tab-stop",
            Self::MonoRubyRunShape => "input.mono-ruby-run-shape",
            Self::RubyRunSplitsCluster => "input.ruby-run-splits-cluster",
            Self::TabStopOutsideLine => "input.tab-stop-outside-line",
            Self::InvalidRegionCount => "input.invalid-region-count",
            Self::InvalidRegionExtent => "input.invalid-region-extent",
            Self::InvalidRegionGap => "input.invalid-region-gap",
        }
    }
}

impl core::fmt::Display for InputErrorCode {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// A rejected shaped-text or paragraph input.
///
/// The fields are deliberately private.
/// The code is stable; the message is explanatory and may be refined without a breaking release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputError {
    code: InputErrorCode,
    range: Option<Range<usize>>,
    message: &'static str,
}

impl InputError {
    pub(crate) const fn new(
        code: InputErrorCode,
        range: Option<Range<usize>>,
        message: &'static str,
    ) -> Self {
        Self {
            code,
            range,
            message,
        }
    }

    /// A stable, language-independent error code.
    #[must_use]
    pub const fn code(&self) -> InputErrorCode {
        self.code
    }

    /// The offending UTF-8 byte range, when one input range is responsible.
    #[must_use]
    pub fn range(&self) -> Option<Range<usize>> {
        self.range.clone()
    }

    /// A short English explanation intended for people, not matching in programs.
    #[must_use]
    pub const fn message(&self) -> &'static str {
        self.message
    }
}

impl core::fmt::Display for InputError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(self.message)
    }
}

impl core::error::Error for InputError {}

#[cfg(test)]
mod error_tests {
    use super::{Cluster, InputError, InputErrorCode, Size};
    use crate::axis::{BlockExtent, InlineExtent};
    use alloc::format;

    #[test]
    fn input_error_and_cluster_accessors_preserve_values() {
        let error = InputError::new(InputErrorCode::UncoveredText, Some(3..7), "test message");
        assert_eq!(error.code(), InputErrorCode::UncoveredText);
        assert_eq!(error.range(), Some(3..7));
        assert_eq!(error.message(), "test message");
        assert_eq!(format!("{error}"), "test message");
        let zero_block = match Size::new(
            InlineExtent::from_units(1_i32),
            BlockExtent::from_units(0_i32),
        ) {
            Err(block_rejection) => block_rejection.code().as_str(),
            Ok(_) => "accepted",
        };
        assert_eq!(zero_block, "input.invalid-size");
        let zero_inline = match Size::new(
            InlineExtent::from_units(0_i32),
            BlockExtent::from_units(1_i32),
        ) {
            Err(inline_rejection) => inline_rejection.code().as_str(),
            Ok(_) => "accepted",
        };
        assert_eq!(zero_inline, "input.invalid-size");

        let cluster = Cluster::new(3..7, InlineExtent::from_units(19));
        assert_eq!(cluster.range(), 3..7);
    }
}

/// A caller-unit font size along the inline and block axes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Size {
    inline: InlineExtent,
    block: BlockExtent,
}

impl Size {
    /// Build a positive, axis-specific size.
    ///
    /// # Errors
    ///
    /// [`InputErrorCode::InvalidSize`] when either axis is not positive.
    pub const fn new(inline: InlineExtent, block: BlockExtent) -> Result<Self, InputError> {
        if !inline.is_positive() || !block.is_positive() {
            return Err(InputError::new(
                InputErrorCode::InvalidSize,
                None,
                "sizes must be positive i32 values",
            ));
        }
        Ok(Self { inline, block })
    }

    /// Build a square size.
    ///
    /// # Errors
    ///
    /// [`InputErrorCode::InvalidSize`] when `size` is not positive.
    pub const fn square(size: i32) -> Result<Self, InputError> {
        Self::new(
            InlineExtent::from_units(size),
            BlockExtent::from_units(size),
        )
    }

    /// The inline-axis em in caller units.
    #[must_use]
    pub const fn inline(self) -> InlineExtent {
        self.inline
    }

    /// The block-axis em in caller units.
    #[must_use]
    pub const fn block(self) -> BlockExtent {
        self.block
    }

    /// Half the size on each axis, rounding an indivisible caller unit upward.
    pub(crate) const fn half_rounded_up(self) -> Self {
        Self {
            inline: self.inline.half_rounded_up(),
            block: self.block.half_rounded_up(),
        }
    }
}

/// The metrics frame used when classifying and spacing a shaped cluster.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Frame {
    /// A Japanese full-em virtual body.
    FullEm,
    /// Proportional metrics, normally used for Western text.
    Proportional,
    /// A half-em virtual body.
    HalfEm,
}

impl Frame {
    test_unit_variants!(pub(crate) const ALL = [FullEm, Proportional, HalfEm]);
}

/// The semantic job of a shaped cluster when code points alone are ambiguous.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ClusterRole {
    /// Ordinary prose, with no additional contextual assertion.
    Text,
    /// A punctuation mark used as a decimal point.
    DecimalPoint,
    /// A punctuation mark used as a digit-group separator.
    DigitGroupSeparator,
    /// A question or exclamation mark used inside a sentence.
    SentenceMedial,
    /// A question or exclamation mark ending a sentence.
    SentenceTerminator,
    /// A European numeral handled as a grouped Japanese numeral.
    GroupedNumeral,
    /// A character inside a unit symbol.
    UnitSymbol,
    /// A Western character used as a symbol of a quantity.
    QuantitySymbol,
    /// A character inside a mathematical or chemical formula.
    Formula,
    /// A bracket delimiting warichu.
    WarichuBracket,
}

/// The paragraph's logical-to-physical writing mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WritingMode {
    /// Inline progression is left-to-right and lines progress top-to-bottom.
    HorizontalTb,
    /// Inline progression is top-to-bottom and lines progress right-to-left.
    VerticalRl,
}

impl WritingMode {
    /// Both writing modes.
    pub const ALL: [Self; 2] = {
        match Self::HorizontalTb {
            Self::HorizontalTb | Self::VerticalRl => {},
        }
        [Self::HorizontalTb, Self::VerticalRl]
    };

    /// This mode, for a caller that converts it.
    #[must_use]
    pub const fn core(self) -> Self {
        self
    }
}

/// One indivisible shaped cluster supplied by the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cluster {
    range: Range<usize>,
    advance: InlineExtent,
    size: Option<Size>,
    frame: Option<Frame>,
    role: Option<ClusterRole>,
}

impl Cluster {
    /// Declare a cluster by UTF-8 byte range and shaped inline advance.
    #[must_use]
    pub const fn new(range: Range<usize>, advance: InlineExtent) -> Self {
        Self {
            range,
            advance,
            size: None,
            frame: None,
            role: None,
        }
    }

    /// Override the stream's size for this cluster.
    #[must_use]
    pub const fn with_size(mut self, size: Size) -> Self {
        self.size = Some(size);
        self
    }

    /// Override the stream's metrics frame for this cluster.
    #[must_use]
    pub const fn with_frame(mut self, frame: Frame) -> Self {
        self.frame = Some(frame);
        self
    }

    /// Supply the document role needed to resolve an ambiguous character.
    #[must_use]
    pub const fn with_role(mut self, role: ClusterRole) -> Self {
        self.role = Some(role);
        self
    }

    /// The source UTF-8 byte range.
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    /// The shaped inline advance in caller units.
    #[must_use]
    pub const fn advance(&self) -> InlineExtent {
        self.advance
    }

    pub(crate) const fn advance_units(&self) -> i32 {
        self.advance.units()
    }

    /// The size override, if present.
    #[must_use]
    pub const fn size_override(&self) -> Option<Size> {
        self.size
    }

    /// The metrics-frame override, if present.
    #[must_use]
    pub const fn frame_override(&self) -> Option<Frame> {
        self.frame
    }

    /// The document-role override, if present.
    #[must_use]
    pub const fn role(&self) -> Option<ClusterRole> {
        self.role
    }
}

/// Validated source text and its already-shaped, indivisible clusters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapedText {
    pub(crate) source: String,
    pub(crate) size: Size,
    pub(crate) frame: Frame,
    pub(crate) clusters: Vec<Cluster>,
}

impl ShapedText {
    /// The original, unnormalized UTF-8 source.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The stream's default size.
    #[must_use]
    pub const fn size(&self) -> Size {
        self.size
    }

    /// The stream's explicit default metrics frame.
    #[must_use]
    pub const fn frame(&self) -> Frame {
        self.frame
    }

    /// The caller's shaped clusters in source order.
    #[must_use]
    pub fn clusters(&self) -> &[Cluster] {
        &self.clusters
    }
}
