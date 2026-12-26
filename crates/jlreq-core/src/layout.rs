// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use alloc::vec::Vec;
use core::fmt;
use core::ops::Range;

use crate::axis::{BlockExtent, BlockOffset, InlineExtent, InlineOffset};
use crate::generated::{RuleAddress, rule_address};
use crate::index::{IndexVec, LineIndex};
use crate::model::{Frame, Size, WritingMode};

/// Attribution of a placed item to the caller's input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlacementOrigin {
    /// An ordinal in the shaped-text cluster slice.
    Cluster(usize),
    /// An ordinal in the paragraph's construct slice.
    Construct(usize),
}

/// A local transform sufficient to draw vertical text and tate-chu-yoko.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CoordinateTransform {
    /// No local transform.
    Identity,
    /// Rotate a horizontal glyph run clockwise into vertical writing.
    RotateClockwise,
    /// Keep a horizontal run upright inside vertical writing.
    TateChuYoko,
}

impl CoordinateTransform {
    /// Every local transform a renderer can receive.
    pub const ALL: [Self; 3] = {
        match Self::Identity {
            Self::Identity | Self::RotateClockwise | Self::TateChuYoko => {},
        }
        [Self::Identity, Self::RotateClockwise, Self::TateChuYoko]
    };
}

/// One placed shaped cluster.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterPlacement {
    pub(crate) origin: PlacementOrigin,
    pub(crate) range: Range<usize>,
    pub(crate) inline: InlineOffset,
    pub(crate) block: BlockOffset,
    pub(crate) advance: InlineExtent,
    pub(crate) size: Size,
    pub(crate) frame: Frame,
    pub(crate) writing_mode: WritingMode,
    pub(crate) transform: CoordinateTransform,
}

impl ClusterPlacement {
    /// The input cluster or construct ordinal responsible for this placement.
    #[must_use]
    pub const fn origin(&self) -> PlacementOrigin {
        self.origin
    }

    /// The original source UTF-8 byte range.
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    /// Logical inline coordinate in caller units.
    #[must_use]
    pub const fn inline(&self) -> InlineOffset {
        self.inline
    }

    /// Logical block coordinate in caller units.
    #[must_use]
    pub const fn block(&self) -> BlockOffset {
        self.block
    }

    /// The placed inline advance in caller units.
    #[must_use]
    pub const fn advance(&self) -> InlineExtent {
        self.advance
    }

    /// The local size at which the cluster was shaped.
    #[must_use]
    pub const fn size(&self) -> Size {
        self.size
    }

    /// The metrics frame supplied for this cluster.
    #[must_use]
    pub const fn frame(&self) -> Frame {
        self.frame
    }

    /// The cluster's local writing mode.
    #[must_use]
    pub const fn writing_mode(&self) -> WritingMode {
        self.writing_mode
    }

    /// The local transform needed before drawing.
    #[must_use]
    pub const fn transform(&self) -> CoordinateTransform {
        self.transform
    }
}

/// One annotation or mark attached to a base construct.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub(crate) construct: usize,
    pub(crate) base_range: Range<usize>,
    pub(crate) range: Range<usize>,
    pub(crate) inline: InlineOffset,
    pub(crate) block: BlockOffset,
    pub(crate) advance: InlineExtent,
    pub(crate) size: Size,
    pub(crate) writing_mode: WritingMode,
    pub(crate) transform: CoordinateTransform,
    pub(crate) symbol: Option<char>,
}

impl Attachment {
    /// The ordinal in the paragraph's construct slice.
    #[must_use]
    pub const fn construct(&self) -> usize {
        self.construct
    }

    /// The paragraph bytes of the actual base span this attachment was placed against.
    #[must_use]
    pub fn base_range(&self) -> Range<usize> {
        self.base_range.clone()
    }

    /// The annotation stream's UTF-8 byte range, or an empty range for a repeated mark.
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    /// Logical inline coordinate in caller units.
    #[must_use]
    pub const fn inline(&self) -> InlineOffset {
        self.inline
    }

    /// Logical block coordinate in caller units.
    #[must_use]
    pub const fn block(&self) -> BlockOffset {
        self.block
    }

    /// The annotation's shaped inline advance.
    #[must_use]
    pub const fn advance(&self) -> InlineExtent {
        self.advance
    }

    /// The annotation size.
    #[must_use]
    pub const fn size(&self) -> Size {
        self.size
    }

    /// The annotation's local writing mode.
    #[must_use]
    pub const fn writing_mode(&self) -> WritingMode {
        self.writing_mode
    }

    /// The local transform needed before drawing.
    #[must_use]
    pub const fn transform(&self) -> CoordinateTransform {
        self.transform
    }

    /// A repeated mark such as an emphasis dot, or None for shaped annotations.
    #[must_use]
    pub const fn symbol(&self) -> Option<char> {
        self.symbol
    }
}

/// One composed line and its read-only placement views.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub(crate) range: Range<usize>,
    pub(crate) inline_origin: InlineOffset,
    pub(crate) block_origin: BlockOffset,
    pub(crate) inline_extent: InlineExtent,
    pub(crate) block_extent: BlockExtent,
    pub(crate) clusters: Vec<ClusterPlacement>,
    pub(crate) attachments: Vec<Attachment>,
    pub(crate) trims: Vec<Trim>,
}

/// Which side of a character's own advance a conditional space was taken off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrimSide {
    /// The space stood before the character: §3.1.2's half em before an opening bracket,
    /// and the leading quarter beside a middle dot.
    Before,
    /// The space stood after the character: §3.1.2's half em after a comma, a full stop or a closing bracket, and the trailing quarter beside a middle dot.
    After,
}

impl TrimSide {
    /// Both sides of a character.
    pub const ALL: [Self; 2] = {
        match Self::Before {
            Self::Before | Self::After => {},
        }
        [Self::Before, Self::After]
    };
}

/// One conditional space the composer found inside a caller's advance and took out of it.
///
/// [ADR 0017](https://github.com/34dipity/jlreq/blob/main/docs/adr/0017-normalized-line-geometry.md) decides that composition works in one geometry — the specification's, in which the five punctuation classes §3.1.2 names occupy half an em and every conditional space is explicit at a boundary.
/// A caller who declares `Frame::FullEm` has supplied an advance with that space already inside it, and the composer subtracts it rather than adding a second one.
///
/// Nothing is taken silently.
/// Every unit removed from an advance the caller measured is reported here with the item it came from, the side it stood on, and the sentence that states it ([ADR 0002](https://github.com/34dipity/jlreq/blob/main/docs/adr/0002-caller-supplied-metrics.md)).
///
/// A trim is not a negative conditional space.
/// Appendix D gives a conditional space a reduction priority, and that priority belongs to the space whichever side of an advance boundary it currently sits on; a trim states where a space already lives and asserts no second one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trim {
    pub(crate) cluster: usize,
    pub(crate) amount: InlineExtent,
    pub(crate) side: TrimSide,
    pub(crate) jlreq: RuleAddress,
}

impl Trim {
    /// The cluster ordinal the amount was taken from.
    #[must_use]
    pub const fn cluster(&self) -> usize {
        self.cluster
    }

    /// How much was taken, in the caller's own units.
    #[must_use]
    pub const fn amount(&self) -> InlineExtent {
        self.amount
    }

    /// Which side of that cluster's advance it stood on.
    #[must_use]
    pub const fn side(&self) -> TrimSide {
        self.side
    }

    /// The specification address that states the space.
    ///
    /// Either §3.1.2 or a Table 1 cell naming a conditional space of that amount with that referent, which is what `xtask conform`'s `check_trims` holds every published case to — so an implementation cannot discharge an overlong line by subtracting an arbitrary quantity from a caller's advance and calling it a trim.
    #[must_use]
    pub const fn jlreq(&self) -> RuleAddress {
        self.jlreq
    }
}

impl Line {
    /// The source bytes on this line.
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    /// The line's logical inline origin.
    #[must_use]
    pub const fn inline_origin(&self) -> InlineOffset {
        self.inline_origin
    }

    /// The line's logical block origin.
    #[must_use]
    pub const fn block_origin(&self) -> BlockOffset {
        self.block_origin
    }

    /// The occupied inline extent, excluding hanging punctuation.
    #[must_use]
    pub const fn inline_extent(&self) -> InlineExtent {
        self.inline_extent
    }

    /// The line's block-axis demand.
    #[must_use]
    pub const fn block_extent(&self) -> BlockExtent {
        self.block_extent
    }

    /// Base cluster placements in source order.
    #[must_use]
    pub fn clusters(&self) -> &[ClusterPlacement] {
        &self.clusters
    }

    /// Every conditional space this line took out of a caller's advance.
    ///
    /// Empty unless the paragraph declares `Frame::FullEm` over one of the five punctuation classes §3.1.2 names.
    /// A renderer needs nothing here: it draws the placements it was given, with the advances it supplied.
    /// A caller reconstructing the **normalized cell** — for a selection highlight, an underline, or a background fill — is the consumer these exist for.
    #[must_use]
    pub fn trims(&self) -> &[Trim] {
        &self.trims
    }

    /// Ruby, emphasis, reference-mark, and script attachments.
    #[must_use]
    pub fn attachments(&self) -> &[Attachment] {
        &self.attachments
    }
}

/// Diagnostic severity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    /// Informational fallback or policy note.
    Info,
    /// Legal output whose quality or fit deserves attention.
    Warning,
    /// Output was preserved, but a requested constraint could not be satisfied.
    Error,
}

impl Severity {
    /// Every diagnostic severity.
    pub const ALL: [Self; 3] = {
        match Self::Info {
            Self::Info | Self::Warning | Self::Error => {},
        }
        [Self::Info, Self::Warning, Self::Error]
    };
}

/// Every diagnostic this crate reports, each stated once with the one rule it cites.
///
/// A code and its address are declared together here and nowhere else, so no site that raises a diagnostic can cite a rule of its own choosing, and `tests/trace_addresses.rs` holds every address to the section of JLReq whose own heading names what the code reports.
/// Before this, each site wrote its code and its address side by side, and `layout.widow` cited §3.1.9, which states the space after a closing bracket, a full stop or a comma at the line end, while the trace cited §3.5.4 for the very decision the diagnostic reports ([widow-threshold](https://github.com/34dipity/jlreq/blob/main/docs/decisions/widow-threshold.md), question 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum DiagnosticCode {
    /// `layout.overfull`: a line is still wider than its measure after every adjustment the style permits.
    Overfull,
    /// `layout.widow`: the last line holds fewer clusters than the paragraph's widow minimum asks for.
    Widow,
    /// `layout.frame-contradicts-advance`: a cluster declares the ideographic frame over an advance that cannot hold the conditional space §3.1.2 puts inside one.
    FrameContradictsAdvance,
    /// `layout.region-overfull`: a region carries a line taller than the block extent it was offered.
    RegionOverfull,
    /// `layout.regions-exhausted`: a capped plan ran out of regions before the run ran out of lines.
    RegionsExhausted,
}

impl DiagnosticCode {
    /// The stable, language-independent code.
    const fn name(self) -> &'static str {
        match self {
            Self::Overfull => "layout.overfull",
            Self::Widow => "layout.widow",
            Self::FrameContradictsAdvance => "layout.frame-contradicts-advance",
            Self::RegionOverfull => "layout.region-overfull",
            Self::RegionsExhausted => "layout.regions-exhausted",
        }
    }

    /// The address of the rule the diagnostic reports, or `None` where no sentence of JLReq states that rule.
    ///
    /// JLReq: §3.8.1 states the necessity of setting every line's end at its aligned position, which an overfull line misses.
    /// JLReq: §3.5.4 states the widow adjustment of paragraphs, whose given number of characters a widow minimum is.
    /// JLReq: §3.1.2 states the conditional space inside the ideographic frame of a punctuation mark, which the advance contradicts.
    /// The two block-axis codes cite nothing: [ADR 0034](https://github.com/34dipity/jlreq/blob/main/docs/adr/0034-the-block-axis-is-a-search-with-no-specification.md) records that cutting lines into regions answers no sentence of JLReq, so a report of what a flow could not do has no rule to cite.
    const fn jlreq(self) -> Option<RuleAddress> {
        match self {
            Self::Overfull => Some(rule_address::SECTION_3_8_1),
            Self::Widow => Some(rule_address::SECTION_3_5_4),
            Self::FrameContradictsAdvance => Some(rule_address::SECTION_3_1_2),
            Self::RegionOverfull | Self::RegionsExhausted => None,
        }
    }
}

/// A stable black-box composition diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub(crate) code: DiagnosticCode,
    pub(crate) severity: Severity,
    pub(crate) range: Option<Range<usize>>,
}

impl Diagnostic {
    /// Explain the layout or flow condition that produced the diagnostic.
    #[must_use]
    pub const fn message(&self) -> &'static str {
        match self.code {
            DiagnosticCode::Overfull => {
                "the line could not be reduced to the measure; its extent exceeds the line extent"
            },
            DiagnosticCode::Widow => {
                "the final line holds fewer base clusters than the widow policy asks for"
            },
            DiagnosticCode::FrameContradictsAdvance => {
                "the cluster advance leaves no room for the space inside the declared frame"
            },
            DiagnosticCode::RegionOverfull => {
                "a region carries a line taller than the block extent it was offered"
            },
            DiagnosticCode::RegionsExhausted => {
                "the plan ran out of regions before the layout ran out of lines"
            },
        }
    }

    /// A stable, language-independent code.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.code.name()
    }

    /// Severity.
    #[must_use]
    pub const fn severity(&self) -> Severity {
        self.severity
    }

    /// The responsible paragraph byte range, if one can be isolated.
    #[must_use]
    pub fn range(&self) -> Option<Range<usize>> {
        self.range.clone()
    }

    /// The stable JLReq 2020 address of the rule this diagnostic reports, or `None` where no sentence of JLReq states it.
    ///
    /// Every diagnostic a composition reports cites a rule: `layout.overfull` §3.8.1, `layout.widow` §3.5.4 and `layout.frame-contradicts-advance` §3.1.2.
    /// The two a block-axis [`flow`](crate::flow) reports cite none, because cutting lines into regions answers no sentence of JLReq.
    #[must_use]
    pub const fn jlreq(&self) -> Option<RuleAddress> {
        self.code.jlreq()
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let severity = match self.severity {
            Severity::Info => "info",
            Severity::Warning => "warning",
            Severity::Error => "error",
        };
        write!(formatter, "{severity}: {}", self.code())?;
        if let Some(range) = self.range.as_ref() {
            write!(formatter, " at bytes {}..{}", range.start, range.end)?;
        }
        match self.jlreq() {
            Some(address) => write!(formatter, " (JLReq {address})"),
            None => Ok(()),
        }
    }
}

/// Complete paragraph layout and diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub(crate) lines: IndexVec<LineIndex, Line>,
    pub(crate) diagnostics: Vec<Diagnostic>,
}

impl Layout {
    pub(crate) const fn empty() -> Self {
        Self {
            lines: IndexVec::empty(),
            diagnostics: Vec::new(),
        }
    }

    /// Lines in logical paragraph order.
    #[must_use]
    pub fn lines(&self) -> &[Line] {
        self.lines.as_slice()
    }

    /// Stable black-box diagnostics in source order.
    #[must_use]
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }
}

/// The writing mode as the traces and the second oracles spell it.
const fn mode_name(mode: WritingMode) -> &'static str {
    match mode {
        WritingMode::HorizontalTb => "horizontal-tb",
        WritingMode::VerticalRl => "vertical-rl",
    }
}

impl fmt::Display for ClusterPlacement {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let origin = match self.origin {
            PlacementOrigin::Cluster(ordinal) => ("cluster", ordinal),
            PlacementOrigin::Construct(ordinal) => ("construct", ordinal),
        };
        write!(
            formatter,
            "{kind} {ordinal} for bytes {start}..{end} at ({inline}, {block}) advance {advance} \
             size {inline_size}x{block_size} {mode}",
            kind = origin.0,
            ordinal = origin.1,
            start = self.range.start,
            end = self.range.end,
            inline = self.inline,
            block = self.block,
            advance = self.advance,
            inline_size = self.size.inline(),
            block_size = self.size.block(),
            mode = mode_name(self.writing_mode),
        )?;
        if self.transform != CoordinateTransform::Identity {
            let transform = match self.transform {
                CoordinateTransform::Identity => "identity",
                CoordinateTransform::RotateClockwise => "rotate-clockwise",
                CoordinateTransform::TateChuYoko => "tate-chu-yoko",
            };
            write!(formatter, " {transform}")?;
        }
        Ok(())
    }
}

impl fmt::Display for Attachment {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "attachment on construct {construct} for annotation bytes {start}..{end} \
             at ({inline}, {block}) advance {advance} size {inline_size}x{block_size} {mode}",
            construct = self.construct,
            start = self.range.start,
            end = self.range.end,
            inline = self.inline,
            block = self.block,
            advance = self.advance,
            inline_size = self.size.inline(),
            block_size = self.size.block(),
            mode = mode_name(self.writing_mode),
        )?;
        if let Some(symbol) = self.symbol {
            write!(formatter, " mark {symbol:?}")?;
        }
        Ok(())
    }
}

impl fmt::Display for Line {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "line bytes {start}..{end} at ({inline}, {block}) {inline_extent}x{block_extent} \
             {clusters} cluster(s)",
            start = self.range.start,
            end = self.range.end,
            inline = self.inline_origin,
            block = self.block_origin,
            inline_extent = self.inline_extent,
            block_extent = self.block_extent,
            clusters = self.clusters.len(),
        )?;
        if !self.attachments.is_empty() {
            write!(formatter, ", {} attachment(s)", self.attachments.len())?;
        }
        Ok(())
    }
}

impl fmt::Display for Layout {
    /// One line per line, then the diagnostics, which already print themselves.
    ///
    /// The composer's own answer, in the form a person reading a failing test or a differential run wants it: `jlreq::TextLayout` prints the physical geometry and this prints the logical layout it was derived from, so the two can be put side by side when they disagree.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.lines.is_empty() && self.diagnostics.is_empty() {
            return formatter.write_str("empty layout");
        }
        for (ordinal, line) in self.lines.iter().enumerate() {
            if ordinal > 0 {
                formatter.write_str("\n")?;
            }
            write!(formatter, "{ordinal}: {line}")?;
        }
        for (ordinal, diagnostic) in self.diagnostics.iter().enumerate() {
            if !self.lines.is_empty() || ordinal > 0 {
                formatter.write_str("\n")?;
            }
            write!(formatter, "{diagnostic}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Attachment, BlockExtent, BlockOffset, ClusterPlacement, CoordinateTransform, Diagnostic,
        DiagnosticCode, Frame, IndexVec, InlineExtent, InlineOffset, Layout, Line, PlacementOrigin,
        Severity, Size, Trim, TrimSide, WritingMode, rule_address,
    };
    use alloc::string::ToString as _;
    use core::fmt::{self, Write as _};

    struct RefuseAt {
        writes: usize,
        at: usize,
        refused: bool,
    }

    impl fmt::Write for RefuseAt {
        fn write_str(&mut self, _: &str) -> fmt::Result {
            if self.writes == self.at {
                self.refused = true;
                Err(fmt::Error)
            } else {
                self.writes = self.writes.checked_add(1_usize).ok_or(fmt::Error)?;
                Ok(())
            }
        }
    }

    fn errors_propagate(value: &impl fmt::Display) {
        for at in 0_usize..64 {
            let mut writer = RefuseAt {
                writes: 0,
                at,
                refused: false,
            };
            let result = write!(&mut writer, "{value}");
            if writer.refused {
                assert_eq!(result, Err(fmt::Error));
            } else {
                assert_eq!(result, Ok(()));
                return;
            }
        }
        panic!("display made too many writes");
    }

    fn display_attachment() -> Attachment {
        Attachment {
            construct: 7,
            base_range: 2..5,
            range: 3..9,
            inline: InlineOffset::from_units(11),
            block: BlockOffset::from_units(-13),
            advance: InlineExtent::from_units(17),
            size: Size::new(InlineExtent::from_units(19), BlockExtent::from_units(23))
                .expect("positive size"),
            writing_mode: WritingMode::VerticalRl,
            transform: CoordinateTransform::TateChuYoko,
            symbol: Some('・'),
        }
    }

    fn display_placement() -> ClusterPlacement {
        ClusterPlacement {
            origin: PlacementOrigin::Construct(2),
            range: 0..3,
            inline: InlineOffset::from_units(5),
            block: BlockOffset::from_units(7),
            advance: InlineExtent::from_units(11),
            size: Size::square(13).expect("positive size"),
            frame: Frame::FullEm,
            writing_mode: WritingMode::HorizontalTb,
            transform: CoordinateTransform::RotateClockwise,
        }
    }

    fn display_diagnostic() -> Diagnostic {
        Diagnostic {
            code: DiagnosticCode::Overfull,
            severity: Severity::Warning,
            range: Some(4..9),
        }
    }

    fn bare_diagnostic() -> Diagnostic {
        Diagnostic {
            range: None,
            severity: Severity::Error,
            ..display_diagnostic()
        }
    }

    /// The composer's own answer, printed the way a person reads it.
    ///
    /// Pinned exactly rather than probed for substrings, for the reason the facade's `the_result_types_read_without_help` gives: the readable defaults exist so nobody hand-assembles these strings again, and a default nobody pinned is a default that drifts.
    #[test]
    fn the_composer_result_types_read_without_help() {
        let attachment = display_attachment();
        assert_eq!(
            attachment.to_string(),
            "attachment on construct 7 for annotation bytes 3..9 at (11, -13) advance 17 \
             size 19x23 vertical-rl mark '・'"
        );

        let placement = display_placement();
        assert_eq!(
            placement.to_string(),
            "construct 2 for bytes 0..3 at (5, 7) advance 11 size 13x13 horizontal-tb \
             rotate-clockwise"
        );

        let plain = ClusterPlacement {
            origin: PlacementOrigin::Cluster(0),
            transform: CoordinateTransform::Identity,
            ..placement.clone()
        };
        assert_eq!(
            plain.to_string(),
            "cluster 0 for bytes 0..3 at (5, 7) advance 11 size 13x13 horizontal-tb"
        );

        let diagnostic = display_diagnostic();
        let bare = bare_diagnostic();

        let line = Line {
            range: 0..3,
            inline_origin: InlineOffset::zero(),
            block_origin: BlockOffset::zero(),
            inline_extent: InlineExtent::from_units(1_000),
            block_extent: BlockExtent::from_units(1_000),
            clusters: alloc::vec![plain.clone()],
            attachments: alloc::vec![attachment.clone()],
            trims: alloc::vec![Trim {
                cluster: 0,
                amount: InlineExtent::from_units(500),
                side: TrimSide::After,
                jlreq: rule_address::SECTION_3_1_2,
            }],
        };
        assert_eq!(
            line.to_string(),
            "line bytes 0..3 at (0, 0) 1000x1000 1 cluster(s), 1 attachment(s)"
        );

        let layout = Layout {
            lines: IndexVec::from_vec(alloc::vec![line.clone()]),
            diagnostics: alloc::vec![diagnostic.clone()],
        };
        assert_eq!(
            layout.to_string(),
            "0: line bytes 0..3 at (0, 0) 1000x1000 1 cluster(s), 1 attachment(s)\n\
             warning: layout.overfull at bytes 4..9 (JLReq 3.8.1)"
        );
        assert_eq!(Layout::empty().to_string(), "empty layout");

        let without_attachments = Line {
            attachments: alloc::vec![],
            ..line.clone()
        };
        let two = Layout {
            lines: IndexVec::from_vec(alloc::vec![line.clone(), without_attachments]),
            diagnostics: alloc::vec![],
        };
        assert_eq!(
            two.to_string(),
            "0: line bytes 0..3 at (0, 0) 1000x1000 1 cluster(s), 1 attachment(s)\n\
             1: line bytes 0..3 at (0, 0) 1000x1000 1 cluster(s)"
        );

        let diagnostics_only = Layout {
            lines: IndexVec::empty(),
            diagnostics: alloc::vec![diagnostic, bare],
        };
        assert_eq!(
            diagnostics_only.to_string(),
            "warning: layout.overfull at bytes 4..9 (JLReq 3.8.1)\n\
             error: layout.overfull (JLReq 3.8.1)"
        );

        errors_propagate(&attachment);
        errors_propagate(&placement);
        errors_propagate(&plain);
        errors_propagate(&line);
        errors_propagate(&two);
        errors_propagate(&diagnostics_only);
    }

    #[test]
    fn diagnostics_render_their_severity_range_and_optional_rule() {
        let diagnostic = display_diagnostic();
        assert_eq!(
            diagnostic.to_string(),
            "warning: layout.overfull at bytes 4..9 (JLReq 3.8.1)"
        );
        let bare = bare_diagnostic();
        assert_eq!(bare.to_string(), "error: layout.overfull (JLReq 3.8.1)");
        let unaddressed = Diagnostic {
            code: DiagnosticCode::RegionOverfull,
            ..diagnostic
        };
        assert_eq!(
            unaddressed.to_string(),
            "warning: layout.region-overfull at bytes 4..9",
            "a diagnostic that cites no rule prints no address rather than an empty one"
        );
    }

    #[test]
    fn equal_diagnostics_without_lines_still_get_separate_records() {
        let diagnostic = display_diagnostic();
        let layout = Layout {
            lines: IndexVec::empty(),
            diagnostics: alloc::vec![diagnostic.clone(), diagnostic.clone()],
        };
        assert_eq!(
            layout.to_string(),
            alloc::format!("{diagnostic}\n{diagnostic}")
        );
        errors_propagate(&layout);
    }

    #[test]
    fn each_layout_and_flow_diagnostic_explains_its_cause() {
        for (code, expected) in [
            (
                DiagnosticCode::Overfull,
                "the line could not be reduced to the measure; its extent exceeds the line extent",
            ),
            (
                DiagnosticCode::Widow,
                "the final line holds fewer base clusters than the widow policy asks for",
            ),
            (
                DiagnosticCode::FrameContradictsAdvance,
                "the cluster advance leaves no room for the space inside the declared frame",
            ),
            (
                DiagnosticCode::RegionOverfull,
                "a region carries a line taller than the block extent it was offered",
            ),
            (
                DiagnosticCode::RegionsExhausted,
                "the plan ran out of regions before the layout ran out of lines",
            ),
        ] {
            let diagnostic = Diagnostic {
                code,
                severity: Severity::Warning,
                range: None,
            };
            assert_eq!(diagnostic.message(), expected);
        }
    }

    #[test]
    fn attachment_and_diagnostic_accessors_preserve_all_fields() {
        let attachment = Attachment {
            construct: 7,
            base_range: 2..5,
            range: 3..9,
            inline: InlineOffset::from_units(11),
            block: BlockOffset::from_units(-13),
            advance: InlineExtent::from_units(17),
            size: Size::new(InlineExtent::from_units(19), BlockExtent::from_units(23))
                .expect("positive size"),
            writing_mode: WritingMode::VerticalRl,
            transform: CoordinateTransform::TateChuYoko,
            symbol: Some('・'),
        };
        assert_eq!(attachment.construct(), 7);
        assert_eq!(attachment.base_range(), 2..5);
        assert_eq!(attachment.range(), 3..9);
        assert_eq!(attachment.inline().units(), 11_i32);
        assert_eq!(attachment.block().units(), -13_i32);
        assert_eq!(attachment.advance().units(), 17_i32);
        assert_eq!(
            attachment.size(),
            Size::new(InlineExtent::from_units(19), BlockExtent::from_units(23),)
                .expect("positive size")
        );
        assert_eq!(attachment.writing_mode(), WritingMode::VerticalRl);
        assert_eq!(attachment.transform(), CoordinateTransform::TateChuYoko);
        assert_eq!(attachment.symbol(), Some('・'));

        let diagnostic = Diagnostic {
            code: DiagnosticCode::Widow,
            severity: Severity::Warning,
            range: Some(5..8),
        };
        assert_eq!(diagnostic.code(), "layout.widow");
        assert_eq!(diagnostic.severity(), Severity::Warning);
        assert_eq!(diagnostic.range(), Some(5..8));
        assert_eq!(diagnostic.jlreq(), Some(rule_address::SECTION_3_5_4));
    }
}
