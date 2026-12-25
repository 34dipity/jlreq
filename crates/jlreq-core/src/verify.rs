// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What must be true of any layout this composer returns.
//!
//! The trace says why a layout came out as it did.
//! This says whether the layout is self-consistent at all — whether the lines partition the source, whether they progress in one direction, whether every placement sits inside the line that claims it, whether every attachment names a construct that exists.
//!
//! It reports rather than panics.
//! This workspace has two `debug_assert!` and no `assert!` in shipped code: an invariant is a typed value the caller decides what to do with, the same way [`Paragraph`] validation returns [`InputError`](crate::InputError) rather than aborting.
//! A test asserts on the report; a fuzz target prints it; a renderer could refuse to draw and say why.
//!
//! What it deliberately does not check: anything requiring the composer's own intermediate state.
//! "The ladder distributed exactly what it needed to" is a statement about numbers that never reach [`Layout`], and re-deriving them here would make this a second composer whose agreement with the first proves nothing.
//! Those belong to the trace, which records the arithmetic as it happens.

use alloc::vec::Vec;
use core::fmt;
use core::ops::Range;

#[cfg(test)]
use crate::axis::InlineOffset;
use crate::axis::{
    Block, BlockExtent, BlockOffset, ExactBlockExtent, InlineExtent, WideExtent, WideOffset,
};
use crate::generated::RuleAddress;
#[cfg(test)]
use crate::generated::rule_address;
use crate::layout::{Attachment, CoordinateTransform, Layout, Line, PlacementOrigin};
use crate::model::WritingMode;
use crate::paragraph::Paragraph;
#[cfg(test)]
use crate::region::Region;
use crate::region::{Flow, FlowLine, RegionPlan};

#[cfg(test)]
#[cfg(jlreq_lean_vectors)]
mod lean_vectors;

#[cfg(kani)]
mod kani_laws;

/// One way a layout failed to be self-consistent.
///
/// Every variant names the line it belongs to, so a report reads as a list of places rather than a list of complaints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Fault {
    /// A line reported a negative inline or block extent.
    ExtentIsNegative {
        /// The line ordinal.
        line: usize,
        /// The inline extent it reported.
        inline: InlineExtent,
        /// The block extent it reported.
        block: BlockExtent,
    },
    /// Lines changed the direction they progress in partway down the paragraph.
    BlockProgressionReverses {
        /// The line whose origin broke the run.
        line: usize,
        /// The direction established by the lines before it, as a sign.
        established: i32,
        /// The step it took instead.
        observed: BlockExtent,
    },
    /// The first line does not start at the beginning of the source.
    CoverageStartsLate {
        /// Where the first line starts.
        observed: usize,
    },
    /// The last line does not reach the end of the source.
    CoverageEndsEarly {
        /// Where the last line ends.
        observed: usize,
        /// Where the source ends.
        source: usize,
    },
    /// Two consecutive lines do not meet: one leaves a gap or overlaps the next.
    LinesDoNotMeet {
        /// The later line.
        line: usize,
        /// Where the previous line ended.
        previous_end: usize,
        /// Where this one starts.
        observed_start: usize,
    },
    /// A line's own byte range is inverted.
    LineRangeIsInverted {
        /// The line ordinal.
        line: usize,
        /// Where it claims to start.
        start: usize,
        /// Where it claims to end.
        end: usize,
    },
    /// A placement claims bytes the line that holds it does not.
    ClusterEscapesItsLine {
        /// The line ordinal.
        line: usize,
        /// The placement's position within the line.
        cluster: usize,
        /// The bytes the placement claims.
        start: usize,
        /// The end of the bytes the placement claims.
        end: usize,
    },
    /// A placement is set in a writing mode other than the paragraph's, with no local transform that would explain it.
    ///
    /// One thing legitimately does this: tate-chu-yoko sets an upright horizontal group inside vertical text, and says so through its transform.
    ClusterOrientationUnexplained {
        /// The line ordinal.
        line: usize,
        /// The placement's position within the line.
        cluster: usize,
    },
    /// A placement reported a negative advance.
    ClusterAdvanceIsNegative {
        /// The line ordinal.
        line: usize,
        /// The placement's position within the line.
        cluster: usize,
        /// The advance it reported.
        advance: InlineExtent,
    },
    /// An attachment names a construct the paragraph does not hold.
    AttachmentNamesNoConstruct {
        /// The line ordinal.
        line: usize,
        /// The attachment's position within the line.
        attachment: usize,
        /// The construct ordinal it named.
        construct: usize,
        /// How many constructs the paragraph holds.
        constructs: usize,
    },
    /// An attachment claims bytes outside its construct's annotation stream.
    ///
    /// An attachment's range indexes the annotation, never the paragraph — so a repeated mark, which has no stream of its own, must claim an empty range.
    AttachmentEscapesItsAnnotation {
        /// The line ordinal.
        line: usize,
        /// The attachment's position within the line.
        attachment: usize,
        /// The end of the bytes the attachment claims.
        end: usize,
        /// How long the annotation stream is, or zero where the construct has none.
        annotation: usize,
    },
    /// An attachment's base is empty, splits a shaped cluster, or escapes its line or construct.
    AttachmentEscapesItsBase {
        /// The line ordinal.
        line: usize,
        /// The attachment ordinal within the line.
        attachment: usize,
        /// The first document byte claimed as the base.
        start: usize,
        /// The byte after the claimed base.
        end: usize,
    },
    /// An attachment is drawn outside the block extent its own line reserved.
    ///
    /// A line that carries ruby, emphasis dots, a reference mark or a superscript reserves room for it in `block_extent`.
    /// Nothing held the drawing to that reservation, and for the whole of 0.1.0's development the two were on opposite sides of the line's origin:
    /// the room was reserved after the body and the annotation was drawn before it, so a line's ruby landed on the line above ([ADR 0031]).
    /// Every fixture had annotations of equal extent on every line, which is the one arrangement in which the mistake cancels.
    ///
    /// [ADR 0031]: https://github.com/34dipity/jlreq/blob/main/docs/adr/0031-a-line-reserves-annotation-space-on-the-wrong-side.md
    AttachmentEscapesItsLine {
        /// The line ordinal.
        line: usize,
        /// The attachment's position within the line.
        attachment: usize,
        /// How far past the line's own box it reaches, along the block axis, in the direction the lines progress in.
        /// Negative means it starts before the line.
        overshoot: BlockExtent,
    },
    /// A placement is attributed to a cluster or construct the paragraph does not hold.
    PlacementNamesNothing {
        /// The line ordinal.
        line: usize,
        /// The placement's position within the line.
        cluster: usize,
        /// The ordinal it named.
        ordinal: usize,
        /// How many items the slice it names holds.
        available: usize,
    },
    /// A line reports taking a conditional space out of a cluster it does not carry.
    ///
    /// A trim is the one place this library subtracts from a number its caller supplied, so it is also the one place a subtraction could be hidden behind a cluster nobody would look at ([ADR 0002](https://github.com/34dipity/jlreq/blob/main/docs/adr/0002-caller-supplied-metrics.md),
    /// [ADR 0017](https://github.com/34dipity/jlreq/blob/main/docs/adr/0017-normalized-line-geometry.md)).
    TrimNamesNoClusterOnTheLine {
        /// The line ordinal.
        line: usize,
        /// The trim's position within the line.
        trim: usize,
        /// The cluster ordinal it named.
        cluster: usize,
    },
    /// A trim states an amount or a rule §3.1.2 does not.
    ///
    /// `xtask conform`'s own `check_trims` holds every *published* case to §3.1.2 or a Table 1 cell.
    /// This holds every layout to it, which is the difference between a promise about the suite and a promise about the library: without it an engine could discharge an overlong line by subtracting an arbitrary quantity from an advance and calling the result a trim, and nothing outside the suite would say otherwise.
    TrimIsNotStatedBySection312 {
        /// The line ordinal.
        line: usize,
        /// The trim's position within the line.
        trim: usize,
        /// The amount it claims to have taken.
        amount: InlineExtent,
        /// The address it cites.
        jlreq: RuleAddress,
    },
    /// A diagnostic points outside the source it was raised against.
    DiagnosticEscapesTheSource {
        /// The diagnostic's position in the layout.
        diagnostic: usize,
        /// The end of the range it named.
        end: usize,
        /// Where the source ends.
        source: usize,
    },
}

impl Fault {
    /// The stable name of this kind of fault.
    ///
    /// There is no wildcard arm: a new [`Fault`] does not compile until it is named.
    /// That is [ADR 0012](https://github.com/34dipity/jlreq/blob/main/docs/adr/0012-outcome-and-detail-compatibility.md)'s frozen-projection requirement met by the compiler rather than by review, the same way [`crate::trace::Fact`] meets it.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match *self {
            Self::ExtentIsNegative { .. } => "extent-is-negative",
            Self::BlockProgressionReverses { .. } => "block-progression-reverses",
            Self::CoverageStartsLate { .. } => "coverage-starts-late",
            Self::CoverageEndsEarly { .. } => "coverage-ends-early",
            Self::LinesDoNotMeet { .. } => "lines-do-not-meet",
            Self::LineRangeIsInverted { .. } => "line-range-is-inverted",
            Self::ClusterEscapesItsLine { .. } => "cluster-escapes-its-line",
            Self::ClusterOrientationUnexplained { .. } => "cluster-orientation-unexplained",
            Self::ClusterAdvanceIsNegative { .. } => "cluster-advance-is-negative",
            Self::AttachmentNamesNoConstruct { .. } => "attachment-names-no-construct",
            Self::AttachmentEscapesItsAnnotation { .. } => "attachment-escapes-its-annotation",
            Self::AttachmentEscapesItsBase { .. } => "attachment-escapes-its-base",
            Self::AttachmentEscapesItsLine { .. } => "attachment-escapes-its-line",
            Self::PlacementNamesNothing { .. } => "placement-names-nothing",
            Self::TrimNamesNoClusterOnTheLine { .. } => "trim-names-no-cluster-on-the-line",
            Self::TrimIsNotStatedBySection312 { .. } => "trim-is-not-stated-by-section-3-1-2",
            Self::DiagnosticEscapesTheSource { .. } => "diagnostic-escapes-the-source",
        }
    }

    /// The line this fault belongs to, where one does.
    ///
    /// There is no wildcard arm, for the same reason [`Fault::kind`] has none.
    #[must_use]
    pub const fn line(&self) -> Option<usize> {
        match *self {
            Self::ExtentIsNegative { line, .. }
            | Self::BlockProgressionReverses { line, .. }
            | Self::LinesDoNotMeet { line, .. }
            | Self::LineRangeIsInverted { line, .. }
            | Self::ClusterEscapesItsLine { line, .. }
            | Self::ClusterOrientationUnexplained { line, .. }
            | Self::ClusterAdvanceIsNegative { line, .. }
            | Self::AttachmentNamesNoConstruct { line, .. }
            | Self::AttachmentEscapesItsAnnotation { line, .. }
            | Self::AttachmentEscapesItsBase { line, .. }
            | Self::AttachmentEscapesItsLine { line, .. }
            | Self::PlacementNamesNothing { line, .. }
            | Self::TrimNamesNoClusterOnTheLine { line, .. }
            | Self::TrimIsNotStatedBySection312 { line, .. } => Some(line),
            Self::CoverageStartsLate { .. }
            | Self::CoverageEndsEarly { .. }
            | Self::DiagnosticEscapesTheSource { .. } => None,
        }
    }
}

/// One way a block-axis flow failed to be self-consistent.
///
/// The inline axis is held to the specification by three engines answering the same requests ([ADR 0024](https://github.com/34dipity/jlreq/blob/main/docs/adr/0024-independent-reference-engines.md)).
/// The block axis cannot be: [`flow`](crate::flow) answers no sentence of JLReq — §2 and §4 are out of this library's scope and `xtask/src/inventory.rs` says why — so a second implementation of it would be a second transcription of this project's own cost function, and three of those agreeing would prove nothing at all.
/// What holds it instead is this: every structural claim a caller may make about a `Flow`, checked on every flow a test or a fuzz target produces, beside an exhaustive oracle that re-derives the optimum for small runs.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum FlowFault {
    /// A region began somewhere other than where the one before it ended.
    RegionsDoNotPartition {
        /// The region ordinal.
        region: usize,
        /// Where it began.
        start: usize,
        /// Where the region before it ended.
        expected: usize,
    },
    /// A region held no lines at all, which is a region that exists for no reason.
    RegionIsEmpty {
        /// The region ordinal.
        region: usize,
    },
    /// A region's stated extent is not what its own lines consume.
    RegionExtentDisagrees {
        /// The region ordinal.
        region: usize,
        /// What the region reported.
        stated: BlockExtent,
        /// What its lines and the gaps between them come to.
        measured: ExactBlockExtent,
    },
    /// A region carries more than it was offered, and more than one line to blame it on.
    RegionOverflowsWithRoomToBreak {
        /// The region ordinal.
        region: usize,
        /// What the region consumes.
        consumed: BlockExtent,
        /// What it was offered.
        offered: BlockExtent,
    },
    /// A region spans a line the caller said must begin one.
    RegionSpansAForcedBreak {
        /// The region ordinal.
        region: usize,
        /// The line that was to begin a region.
        line: usize,
    },
    /// The placed range is not the prefix the regions actually cover.
    PlacedDisagreesWithTheRegions {
        /// What the flow reported as placed.
        placed: Range<usize>,
        /// What its regions cover.
        covered: Range<usize>,
    },
    /// A region was offered an extent the plan does not state for it.
    RegionOfferDisagreesWithThePlan {
        /// The region ordinal.
        region: usize,
        /// What the region reported being offered.
        stated: BlockExtent,
        /// What the plan offers at that ordinal.
        planned: BlockExtent,
    },
}

impl fmt::Display for FlowFault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RegionsDoNotPartition {
                region,
                start,
                expected,
            } => write!(
                formatter,
                "region {region} begins at line {start}, but the one before it ended at {expected}"
            ),
            Self::RegionIsEmpty { region } => write!(formatter, "region {region} holds no lines"),
            Self::RegionExtentDisagrees {
                region,
                stated,
                measured,
            } => write!(
                formatter,
                "region {region} states {stated} of block extent; its lines come to {measured}"
            ),
            Self::RegionOverflowsWithRoomToBreak {
                region,
                consumed,
                offered,
            } => write!(
                formatter,
                "region {region} consumes {consumed} of {offered} and holds more than one line"
            ),
            Self::RegionSpansAForcedBreak { region, line } => write!(
                formatter,
                "region {region} spans line {line}, which must begin a region"
            ),
            Self::PlacedDisagreesWithTheRegions { placed, covered } => write!(
                formatter,
                "the flow reports {start}..{end} placed; its regions cover {from}..{to}",
                start = placed.start,
                end = placed.end,
                from = covered.start,
                to = covered.end
            ),
            Self::RegionOfferDisagreesWithThePlan {
                region,
                stated,
                planned,
            } => write!(
                formatter,
                "region {region} says it was offered {stated}; the plan offers {planned}"
            ),
        }
    }
}

/// Everything that was not true of one block-axis flow.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FlowReport {
    faults: Vec<FlowFault>,
}

impl FlowReport {
    /// Whether the flow satisfied every invariant this release checks.
    #[must_use]
    pub fn is_sound(&self) -> bool {
        self.faults.is_empty()
    }

    /// The faults, in the order they were found.
    #[must_use]
    pub fn faults(&self) -> &[FlowFault] {
        &self.faults
    }
}

impl fmt::Display for FlowReport {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.faults.is_empty() {
            return formatter.write_str("the flow is sound");
        }
        for fault in &self.faults {
            writeln!(formatter, "{fault}")?;
        }
        Ok(())
    }
}

/// Check a flow against the run of lines and the plan it was made from.
///
/// Relational for the same reason [`inspect`] is: a region's line range means nothing without the run it indexes, and its offered extent means nothing without the plan that offered it.
#[must_use]
pub fn inspect_flow(flow: &Flow, lines: &[FlowLine], plan: &RegionPlan) -> FlowReport {
    let mut report = FlowReport::default();
    let mut cursor = 0;
    for (ordinal, region) in flow.regions().iter().enumerate() {
        let span = region.lines();
        if span.start != cursor {
            report.faults.push(FlowFault::RegionsDoNotPartition {
                region: ordinal,
                start: span.start,
                expected: cursor,
            });
        }
        if span.start >= span.end {
            report
                .faults
                .push(FlowFault::RegionIsEmpty { region: ordinal });
        }
        let planned = plan.offered_at(ordinal);
        if region.offered() != planned {
            report
                .faults
                .push(FlowFault::RegionOfferDisagreesWithThePlan {
                    region: ordinal,
                    stated: region.offered(),
                    planned,
                });
        }
        let mut measured = ExactBlockExtent::zero();
        for (at, line) in lines.iter().enumerate().take(span.end).skip(span.start) {
            measured = measured.clamped_add(ExactBlockExtent::from_extent(line.block_extent()));
            if at > span.start {
                measured = measured.clamped_add(ExactBlockExtent::from_extent(plan.line_gap()));
                if line.starts_region() {
                    report.faults.push(FlowFault::RegionSpansAForcedBreak {
                        region: ordinal,
                        line: at,
                    });
                }
            }
        }
        if ExactBlockExtent::from_extent(region.block_extent()) != measured {
            report.faults.push(FlowFault::RegionExtentDisagrees {
                region: ordinal,
                stated: region.block_extent(),
                measured,
            });
        }
        if region.block_extent() > region.offered() && span.len() > 1 {
            report
                .faults
                .push(FlowFault::RegionOverflowsWithRoomToBreak {
                    region: ordinal,
                    consumed: region.block_extent(),
                    offered: region.offered(),
                });
        }
        cursor = span.end;
    }
    let covered = flow.regions().first().map_or(0..0, |first| {
        first.lines().start..flow.regions().last().map_or(0, |last| last.lines().end)
    });
    if flow.placed() != covered {
        report
            .faults
            .push(FlowFault::PlacedDisagreesWithTheRegions {
                placed: flow.placed(),
                covered,
            });
    }
    report
}

/// Everything that was not true of one layout.
///
/// An empty report is the answer a caller wants; [`Report::is_sound`] says so without making them count.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Report {
    faults: Vec<Fault>,
}

impl Report {
    /// Whether the layout satisfied every invariant this release checks.
    #[must_use]
    pub fn is_sound(&self) -> bool {
        self.faults.is_empty()
    }

    /// The faults, in the order they were found.
    #[must_use]
    pub fn faults(&self) -> &[Fault] {
        &self.faults
    }

    fn note(&mut self, fault: Fault) {
        self.faults.push(fault);
    }
}

/// Check a layout against the paragraph it was composed from.
///
/// The paragraph is needed because most of these invariants are relational: a line's bytes mean nothing without the source they index, and an attachment's construct ordinal means nothing without the construct list it indexes.
#[must_use]
pub fn inspect(layout: &Layout, paragraph: &Paragraph) -> Report {
    let mut report = Report::default();
    let source = paragraph.text().source().len();

    check_coverage(layout.lines(), source, &mut report);
    check_progression(layout.lines(), &mut report);
    for (ordinal, line) in layout.lines().iter().enumerate() {
        check_line(ordinal, line, paragraph, &mut report);
    }
    for (ordinal, diagnostic) in layout.diagnostics().iter().enumerate() {
        if let Some(range) = diagnostic.range() {
            if range.end > source {
                report.note(Fault::DiagnosticEscapesTheSource {
                    diagnostic: ordinal,
                    end: range.end,
                    source,
                });
            }
        }
    }
    report
}

/// Every trim names a cluster this line carries, took something, and cites §3.1.2.
///
/// The cluster is checked against the line's own *source range* rather than against its placements: a structure is one placement over several clusters, so a furiwake column's own trim is real and has no placement of its own to be found in.
fn check_trims(ordinal: usize, line: &Line, paragraph: &Paragraph, report: &mut Report) {
    let clusters = paragraph.text().clusters();
    let bounds = line.range();
    for (index, trim) in line.trims().iter().enumerate() {
        let cluster = trim.cluster();
        let carried = clusters
            .get(cluster)
            .is_some_and(|held| encloses(&bounds, &held.range()));
        if !carried {
            report.note(Fault::TrimNamesNoClusterOnTheLine {
                line: ordinal,
                trim: index,
                cluster,
            });
        }
        if !trim.amount().is_positive() || !states_a_trim(trim.jlreq()) {
            report.note(Fault::TrimIsNotStatedBySection312 {
                line: ordinal,
                trim: index,
                amount: trim.amount(),
                jlreq: trim.jlreq(),
            });
        }
    }
}

/// Whether an address states a conditional space: §3.1.2, or a cell of Table 1.
///
/// The same two forms `xtask conform`'s own `check_trims` accepts, stated here because this crate has no access to that gate and a caller running `verify` in production has no access to either.
fn states_a_trim(jlreq: RuleAddress) -> bool {
    const FIRST_TABLE_CLASS: u8 = 1;
    const LAST_TABLE_CLASS: u8 = 30;
    jlreq.section() == Some("3.1.2")
        || jlreq.cell().is_some_and(|(table, before, after)| {
            table == "B.1"
                && (FIRST_TABLE_CLASS..=LAST_TABLE_CLASS).contains(&before)
                && (FIRST_TABLE_CLASS..=LAST_TABLE_CLASS).contains(&after)
        })
}

/// The lines partition the source: they start at its start, meet end to end, and finish at its end.
/// A layout that dropped or duplicated input would show up here and nowhere else.
fn check_coverage(lines: &[Line], source: usize, report: &mut Report) {
    let Some(first) = lines.first() else {
        if source != 0 {
            report.note(Fault::CoverageEndsEarly {
                observed: 0,
                source,
            });
        }
        return;
    };
    if first.range().start != 0 {
        report.note(Fault::CoverageStartsLate {
            observed: first.range().start,
        });
    }
    let mut previous_end = Some(first.range().start);
    let mut final_end = first.range().start;
    for (ordinal, line) in lines.iter().enumerate() {
        let range = line.range();
        final_end = range.end;
        if range.start > range.end {
            report.note(Fault::LineRangeIsInverted {
                line: ordinal,
                start: range.start,
                end: range.end,
            });
            previous_end = None;
            continue;
        }
        if let Some(before) = previous_end {
            if range.start != before {
                report.note(Fault::LinesDoNotMeet {
                    line: ordinal,
                    previous_end: before,
                    observed_start: range.start,
                });
            }
        }
        previous_end = Some(range.end);
    }
    if final_end != source {
        report.note(Fault::CoverageEndsEarly {
            observed: final_end,
            source,
        });
    }
}

/// Lines progress in one direction.
/// Which one depends on the writing mode and on the caller's coordinate conventions, so this checks the weaker, mode-independent thing: the sequence of block origins never reverses.
/// A layout that stepped forward and then back would overlap two lines wherever it turned.
fn check_progression(lines: &[Line], report: &mut Report) {
    let mut established = 0_i32;
    let mut previous: Option<BlockOffset> = None;
    for (ordinal, line) in lines.iter().enumerate() {
        let origin = line.block_origin();
        if let Some(last) = previous {
            let step = last.extent_to(origin);
            let sign = step.signum();
            if sign != 0_i32 {
                if established != 0_i32 && sign != established {
                    report.note(Fault::BlockProgressionReverses {
                        line: ordinal,
                        established,
                        observed: step,
                    });
                }
                established = sign;
            }
        }
        previous = Some(origin);
    }
}

fn check_line(ordinal: usize, line: &Line, paragraph: &Paragraph, report: &mut Report) {
    let mode = paragraph.writing_mode();
    let constructs = paragraph.constructs().len();
    if line.inline_extent().is_negative() || line.block_extent().is_negative() {
        report.note(Fault::ExtentIsNegative {
            line: ordinal,
            inline: line.inline_extent(),
            block: line.block_extent(),
        });
    }
    let bounds = line.range();
    let inputs = paragraph.text().clusters().len();
    for (index, cluster) in line.clusters().iter().enumerate() {
        let (named, available) = match cluster.origin() {
            PlacementOrigin::Cluster(named) => (named, inputs),
            PlacementOrigin::Construct(named) => (named, constructs),
        };
        if named >= available {
            report.note(Fault::PlacementNamesNothing {
                line: ordinal,
                cluster: index,
                ordinal: named,
                available,
            });
        }
        let range = cluster.range();
        if !encloses(&bounds, &range) {
            report.note(Fault::ClusterEscapesItsLine {
                line: ordinal,
                cluster: index,
                start: range.start,
                end: range.end,
            });
        }
        if cluster.writing_mode() != mode && cluster.transform() != CoordinateTransform::TateChuYoko
        {
            report.note(Fault::ClusterOrientationUnexplained {
                line: ordinal,
                cluster: index,
            });
        }
        if cluster.advance().is_negative() {
            report.note(Fault::ClusterAdvanceIsNegative {
                line: ordinal,
                cluster: index,
                advance: cluster.advance(),
            });
        }
    }
    check_trims(ordinal, line, paragraph, report);
    check_attachments(ordinal, line, paragraph, report);
}

fn check_attachments(ordinal: usize, line: &Line, paragraph: &Paragraph, report: &mut Report) {
    let mode = paragraph.writing_mode();
    let constructs = paragraph.constructs().len();
    for (index, attachment) in line.attachments().iter().enumerate() {
        let construct = attachment.construct();
        let Some(owner) = paragraph.constructs().get(construct) else {
            report.note(Fault::AttachmentNamesNoConstruct {
                line: ordinal,
                attachment: index,
                construct,
                constructs,
            });
            continue;
        };
        let range = attachment.range();
        let annotation = owner.annotation_len().unwrap_or(0);
        if range.start > range.end || range.end > annotation {
            report.note(Fault::AttachmentEscapesItsAnnotation {
                line: ordinal,
                attachment: index,
                end: range.end,
                annotation,
            });
        }
        let base = attachment.base_range();
        if !attachment_base_is_covered(
            &base,
            &line.range(),
            &owner.range(),
            ClusterBoundaries {
                start: paragraph.text().cluster_boundary(base.start),
                end: paragraph.text().cluster_boundary(base.end),
            },
        ) {
            report.note(Fault::AttachmentEscapesItsBase {
                line: ordinal,
                attachment: index,
                start: base.start,
                end: base.end,
            });
        }
        if let Some(overshoot) = block_overshoot(line, attachment, mode) {
            report.note(Fault::AttachmentEscapesItsLine {
                line: ordinal,
                attachment: index,
                overshoot,
            });
        }
    }
}

#[derive(Clone, Copy)]
struct ClusterBoundaries {
    start: bool,
    end: bool,
}

const fn attachment_base_is_covered(
    base: &Range<usize>,
    line: &Range<usize>,
    construct: &Range<usize>,
    boundaries: ClusterBoundaries,
) -> bool {
    base.start < base.end
        && encloses(line, base)
        && encloses(construct, base)
        && boundaries.start
        && boundaries.end
}

/// How far an attachment reaches past its own line's block box, or `None` when it is inside.
///
/// Everything is measured in the direction the lines progress in, which is what lets the sign mean what [`Fault::AttachmentEscapesItsLine`] says it means — negative before the line, positive after it — in both writing modes at once.
///
/// An earlier version stated the box as an interval between the origin and the origin plus the extent, taken in whichever order those two fall, so that the check would hold without agreeing with the composer about which direction is forward.
/// It held, and the **sign** did not: an interval taken in whichever order its ends fall has forgotten which end came first, and in vertical composition — where the lines progress in −x — an attachment sitting *before* the line was reported as being after it.
/// Multiplying by the step first keeps the order and costs one multiplication.
fn block_overshoot(line: &Line, attachment: &Attachment, mode: WritingMode) -> Option<BlockExtent> {
    let oriented = |value: WideOffset<Block>| match mode {
        WritingMode::HorizontalTb => value,
        WritingMode::VerticalRl => value.reflected(),
    };

    let low = oriented(WideOffset::from_offset(line.block_origin()));
    let high = low.advanced_by(WideExtent::from_extent(line.block_extent()));
    let near = oriented(WideOffset::from_offset(attachment.block()));
    let past = near.advanced_by(WideExtent::from_extent(attachment.size().block()));

    if near >= low && past <= high {
        return None;
    }

    let before = near.extent_to(low).max(WideExtent::zero());
    let after = high.extent_to(past).max(WideExtent::zero());
    let overshoot = if after >= before {
        after
    } else {
        before.reflected()
    };
    Some(overshoot.narrow())
}

/// A 64-bit quantity narrowed for reporting, saturating rather than wrapping.
///
/// The same narrowing `pipeline::placement` does, written again here because `verify` sits in its own layer and `xtask direction` does not let it reach the pipeline.
#[cfg(test)]
fn clamp(value: i64) -> i32 {
    WideExtent::<Block>::from_wide(value).narrow().units()
}

/// Whether `outer` covers `inner`, treating an inverted `inner` as escaping.
const fn encloses(outer: &Range<usize>, inner: &Range<usize>) -> bool {
    inner.start <= inner.end && inner.start >= outer.start && inner.end <= outer.end
}

impl fmt::Display for Fault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = self.kind();
        match self.line() {
            Some(line) => write!(formatter, "L{line:02} {kind}"),
            None => write!(formatter, "P   {kind}"),
        }
    }
}

impl fmt::Display for Report {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.faults.is_empty() {
            return write!(formatter, "sound");
        }
        for (ordinal, fault) in self.faults.iter().enumerate() {
            if ordinal > 0 {
                write!(formatter, "; ")?;
            }
            write!(formatter, "{fault}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;
    use core::ops::Range;

    use super::{
        BlockExtent, BlockOffset, CoordinateTransform, Fault, Flow, FlowFault, FlowLine,
        InlineExtent, InlineOffset, Layout, Line, Paragraph, Region, RegionPlan, Report,
        WritingMode, block_overshoot, check_line, clamp, encloses, inspect, inspect_flow,
        rule_address, states_a_trim,
    };
    use alloc::string::ToString as _;
    use alloc::vec;

    use crate::layout::{
        Attachment, ClusterPlacement, Diagnostic, DiagnosticCode, PlacementOrigin, Severity, Trim,
        TrimSide,
    };
    use crate::model::{Cluster, Frame, ShapedText, Size};
    use crate::paragraph::Break;
    use crate::style::Style;

    fn em() -> Size {
        Size::square(1_000).expect("a square em is a valid size")
    }

    fn shaped(source: &str) -> ShapedText {
        let mut scalars = source.char_indices();
        let clusters = core::iter::from_fn(|| {
            let (start, _) = scalars.next()?;
            Some(Cluster::new(
                start..scalars.offset(),
                InlineExtent::from_units(1_000),
            ))
        });
        ShapedText::new(source, em(), Frame::FullEm, clusters).expect("ordinary clusters shape")
    }

    fn paragraph(source: &str, extent: i32) -> Paragraph {
        Paragraph::builder(shaped(source), InlineExtent::from_units(extent))
            .breaks(
                source
                    .char_indices()
                    .skip(1)
                    .map(|(offset, _)| Break::allowed(offset)),
            )
            .build()
            .expect("an ordinary paragraph builds")
    }

    /// A line the composer did not produce, so a negative case can state exactly one broken thing rather than hoping the composer can be talked into breaking it.
    fn line(range: Range<usize>, block_origin: BlockOffset) -> Line {
        Line {
            range,
            inline_origin: InlineOffset::zero(),
            block_origin,
            inline_extent: InlineExtent::from_units(1_000),
            block_extent: BlockExtent::from_units(1_000),
            clusters: Vec::new(),
            attachments: Vec::new(),
            trims: Vec::new(),
        }
    }

    fn placement(range: Range<usize>) -> ClusterPlacement {
        ClusterPlacement {
            origin: PlacementOrigin::Cluster(range.start.checked_div(3).unwrap_or_default()),
            range,
            inline: InlineOffset::zero(),
            block: BlockOffset::zero(),
            advance: InlineExtent::from_units(1_000),
            size: em(),
            frame: Frame::FullEm,
            writing_mode: WritingMode::HorizontalTb,
            transform: CoordinateTransform::Identity,
        }
    }

    fn attachment(construct: usize, range: Range<usize>) -> Attachment {
        Attachment {
            construct,
            base_range: 0..3,
            range,
            inline: InlineOffset::zero(),
            block: BlockOffset::zero(),
            advance: InlineExtent::from_units(500),
            size: em(),
            writing_mode: WritingMode::HorizontalTb,
            transform: CoordinateTransform::Identity,
            symbol: None,
        }
    }

    fn layout(lines: Vec<Line>, diagnostics: Vec<Diagnostic>) -> Layout {
        Layout {
            lines: crate::index::IndexVec::from_vec(lines),
            diagnostics,
        }
    }

    fn geometry_faults() -> Vec<Fault> {
        vec![
            Fault::ExtentIsNegative {
                line: 0,
                inline: InlineExtent::from_units(-1),
                block: BlockExtent::zero(),
            },
            Fault::BlockProgressionReverses {
                line: 2,
                established: 1_i32,
                observed: BlockExtent::from_units(-1_000),
            },
            Fault::CoverageStartsLate { observed: 3 },
            Fault::CoverageEndsEarly {
                observed: 6,
                source: 9,
            },
            Fault::LinesDoNotMeet {
                line: 1,
                previous_end: 6,
                observed_start: 9,
            },
            Fault::LineRangeIsInverted {
                line: 0,
                start: 6,
                end: 3,
            },
            Fault::ClusterEscapesItsLine {
                line: 0,
                cluster: 1,
                start: 0,
                end: 12,
            },
            Fault::ClusterOrientationUnexplained {
                line: 0,
                cluster: 2,
            },
            Fault::ClusterAdvanceIsNegative {
                line: 0,
                cluster: 3,
                advance: InlineExtent::from_units(-1),
            },
        ]
    }

    fn attachment_faults() -> Vec<Fault> {
        vec![
            Fault::AttachmentNamesNoConstruct {
                line: 0,
                attachment: 0,
                construct: 4,
                constructs: 1,
            },
            Fault::AttachmentEscapesItsLine {
                line: 1,
                attachment: 0,
                overshoot: BlockExtent::from_units(-500),
            },
            Fault::AttachmentEscapesItsAnnotation {
                line: 0,
                attachment: 0,
                end: 30,
                annotation: 6,
            },
            Fault::AttachmentEscapesItsBase {
                line: 0,
                attachment: 0,
                start: 0,
                end: 0,
            },
        ]
    }

    fn attribution_faults() -> Vec<Fault> {
        vec![
            Fault::PlacementNamesNothing {
                line: 0,
                cluster: 0,
                ordinal: 9,
                available: 3,
            },
            Fault::DiagnosticEscapesTheSource {
                diagnostic: 0,
                end: 40,
                source: 9,
            },
            Fault::TrimNamesNoClusterOnTheLine {
                line: 0,
                trim: 0,
                cluster: 9,
            },
            Fault::TrimIsNotStatedBySection312 {
                line: 0,
                trim: 0,
                amount: InlineExtent::zero(),
                jlreq: rule_address::SECTION_3_8_1,
            },
        ]
    }

    fn every_fault() -> Vec<Fault> {
        let mut faults = geometry_faults();
        faults.extend(attachment_faults());
        faults.extend(attribution_faults());
        let mut seen = [false; 17];
        for fault in &faults {
            let index = match fault {
                Fault::ExtentIsNegative { .. } => 0,
                Fault::BlockProgressionReverses { .. } => 1,
                Fault::CoverageStartsLate { .. } => 2,
                Fault::CoverageEndsEarly { .. } => 3,
                Fault::LinesDoNotMeet { .. } => 4,
                Fault::LineRangeIsInverted { .. } => 5,
                Fault::ClusterEscapesItsLine { .. } => 6,
                Fault::ClusterOrientationUnexplained { .. } => 7,
                Fault::ClusterAdvanceIsNegative { .. } => 8,
                Fault::AttachmentNamesNoConstruct { .. } => 9,
                Fault::AttachmentEscapesItsAnnotation { .. } => 10,
                Fault::AttachmentEscapesItsLine { .. } => 11,
                Fault::PlacementNamesNothing { .. } => 12,
                Fault::DiagnosticEscapesTheSource { .. } => 13,
                Fault::TrimNamesNoClusterOnTheLine { .. } => 14,
                Fault::TrimIsNotStatedBySection312 { .. } => 15,
                Fault::AttachmentEscapesItsBase { .. } => 16,
            };
            assert!(!seen[index], "duplicate fault fixture");
            seen[index] = true;
        }
        assert!(seen.into_iter().all(core::convert::identity));
        faults
    }

    /// A line of a stated block box, and an attachment placed at a stated point in it.
    ///
    /// `block_overshoot` reads four numbers and the writing mode, so the fixtures state exactly those and nothing else: a case built by composing would be asserting the composer's arithmetic as well, which is the agreement ADR 0031 found had gone wrong.
    fn boxed_line(block_origin: BlockOffset, block_extent: BlockExtent) -> Line {
        let mut held = line(0..3, block_origin);
        held.block_extent = block_extent;
        held
    }

    fn placed_attachment(block: BlockOffset, block_size: BlockExtent) -> Attachment {
        let mut held = attachment(0, 0..3);
        held.block = block;
        held.size =
            Size::new(InlineExtent::from_units(1_000), block_size).expect("a stated block size");
        held
    }

    /// An attachment inside its line's block box overshoots by nothing, in both modes.
    ///
    /// The box is an interval taken in whichever order the origin and the origin plus the extent fall, so the check holds without agreeing with the composer about which way the block axis runs.
    /// The boundary cases are what say the interval is closed: an attachment whose own edge sits exactly on the line's is inside it.
    #[test]
    fn an_attachment_on_its_lines_own_edge_is_inside_it() {
        let horizontal = boxed_line(BlockOffset::zero(), BlockExtent::from_units(1_000));
        for held in [
            placed_attachment(BlockOffset::zero(), BlockExtent::from_units(1)),
            placed_attachment(BlockOffset::from_units(999), BlockExtent::from_units(1)),
            placed_attachment(BlockOffset::zero(), BlockExtent::from_units(1_000)),
            placed_attachment(BlockOffset::from_units(500), BlockExtent::from_units(250)),
        ] {
            assert_eq!(
                block_overshoot(&horizontal, &held, WritingMode::HorizontalTb),
                None,
                "{held:?}"
            );
        }

        let vertical = boxed_line(BlockOffset::zero(), BlockExtent::from_units(1_000));
        for held in [
            placed_attachment(BlockOffset::zero(), BlockExtent::from_units(1)),
            placed_attachment(BlockOffset::from_units(-999), BlockExtent::from_units(1)),
            placed_attachment(BlockOffset::zero(), BlockExtent::from_units(1_000)),
            placed_attachment(BlockOffset::from_units(-500), BlockExtent::from_units(250)),
        ] {
            assert_eq!(
                block_overshoot(&vertical, &held, WritingMode::VerticalRl),
                None,
                "{held:?}"
            );
        }
    }

    /// An attachment past either end is reported, with the sign a reader needs.
    #[test]
    fn an_attachment_past_either_end_is_reported_in_the_direction_lines_progress() {
        let held = boxed_line(BlockOffset::zero(), BlockExtent::from_units(1_000));
        assert_eq!(
            block_overshoot(
                &held,
                &placed_attachment(BlockOffset::from_units(-1), BlockExtent::from_units(1)),
                WritingMode::HorizontalTb
            ),
            Some(BlockExtent::from_units(-1))
        );
        assert_eq!(
            block_overshoot(
                &held,
                &placed_attachment(BlockOffset::from_units(1_000), BlockExtent::from_units(1)),
                WritingMode::HorizontalTb
            ),
            Some(BlockExtent::from_units(1))
        );

        assert_eq!(
            block_overshoot(
                &held,
                &placed_attachment(BlockOffset::from_units(1), BlockExtent::from_units(1)),
                WritingMode::VerticalRl
            ),
            Some(BlockExtent::from_units(-1))
        );
        assert_eq!(
            block_overshoot(
                &held,
                &placed_attachment(BlockOffset::from_units(-1_000), BlockExtent::from_units(1)),
                WritingMode::VerticalRl
            ),
            Some(BlockExtent::from_units(1))
        );

        assert_eq!(
            block_overshoot(
                &held,
                &placed_attachment(BlockOffset::from_units(-5), BlockExtent::from_units(1_010)),
                WritingMode::HorizontalTb
            ),
            Some(BlockExtent::from_units(5))
        );
        assert_eq!(
            block_overshoot(
                &held,
                &placed_attachment(BlockOffset::from_units(-10), BlockExtent::from_units(1_010)),
                WritingMode::HorizontalTb
            ),
            Some(BlockExtent::from_units(-10))
        );
        assert_eq!(
            block_overshoot(
                &held,
                &placed_attachment(BlockOffset::from_units(-10), BlockExtent::from_units(1_020)),
                WritingMode::HorizontalTb
            ),
            Some(BlockExtent::from_units(10))
        );

        let point = boxed_line(BlockOffset::zero(), BlockExtent::from_units(0));
        assert_eq!(
            block_overshoot(
                &point,
                &placed_attachment(BlockOffset::zero(), BlockExtent::from_units(1)),
                WritingMode::HorizontalTb
            ),
            Some(BlockExtent::from_units(1))
        );
        assert_eq!(
            block_overshoot(
                &point,
                &placed_attachment(BlockOffset::zero(), BlockExtent::from_units(1)),
                WritingMode::VerticalRl
            ),
            Some(BlockExtent::from_units(1))
        );
    }

    /// A line of no extent at all is sound; `< 0` and `<= 0` differ at exactly zero, and an empty paragraph's own line is zero.
    #[test]
    fn a_line_of_no_extent_is_sound_and_a_negative_one_is_not() {
        let held = paragraph("日本語", 3_000);
        for (inline, block, faulted) in [
            (0_i32, 0_i32, false),
            (1_000_i32, 0_i32, false),
            (0_i32, 1_000_i32, false),
            (-1_i32, 0_i32, true),
            (0_i32, -1_i32, true),
        ] {
            let mut subject = line(0..9, BlockOffset::zero());
            subject.inline_extent = InlineExtent::from_units(inline);
            subject.block_extent = BlockExtent::from_units(block);
            let mut report = Report::default();
            check_line(0, &subject, &held, &mut report);
            assert_eq!(
                report
                    .faults()
                    .iter()
                    .any(|fault| matches!(fault, Fault::ExtentIsNegative { .. })),
                faulted,
                "inline {inline} block {block}"
            );
        }
    }

    /// The narrowing saturates rather than wrapping, at both ends and in between.
    #[test]
    fn the_reported_quantity_saturates_at_both_ends() {
        assert_eq!(clamp(0), 0_i32);
        assert_eq!(clamp(1), 1_i32);
        assert_eq!(clamp(-1), -1_i32);
        assert_eq!(clamp(i64::from(i32::MAX)), i32::MAX);
        assert_eq!(clamp(i64::from(i32::MIN)), i32::MIN);
        assert_eq!(clamp(2_147_483_648), i32::MAX);
        assert_eq!(clamp(-2_147_483_649), i32::MIN);
        assert_eq!(clamp(i64::MAX), i32::MAX);
        assert_eq!(clamp(i64::MIN), i32::MIN);
    }

    /// One flow holding one of every `FlowFault`, built by hand.
    ///
    /// `flow` never produces these: a search that partitioned its own run wrongly would be a different defect from the one this reports.
    /// The report exists for the caller who builds a `Flow` some other way, and for the fuzz target, so the fixture is built here where the fields are reachable.
    fn faulty_flow() -> (Flow, Vec<FlowLine>, RegionPlan) {
        let lines = vec![
            FlowLine::new(0..3, BlockExtent::from_units(1_000), 0).expect("a line"),
            FlowLine::new(3..6, BlockExtent::from_units(1_000), 0)
                .expect("a line")
                .starting_a_region(),
            FlowLine::new(6..9, BlockExtent::from_units(1_000), 0).expect("a line"),
        ];
        let plan = RegionPlan::builder(BlockExtent::from_units(1_000))
            .extents([BlockExtent::from_units(500)])
            .build()
            .expect("a plan");
        let flow = Flow {
            regions: vec![
                Region {
                    lines: 0..2,
                    block_extent: BlockExtent::from_units(1_500),
                    offered: BlockExtent::from_units(400),
                },
                Region {
                    lines: 1..1,
                    block_extent: BlockExtent::zero(),
                    offered: BlockExtent::from_units(1_000),
                },
            ],

            placed: 0..3,
            diagnostics: Vec::new(),
        };
        (flow, lines, plan)
    }

    #[test]
    fn the_flow_fixture_holds_one_of_every_flow_fault() {
        let (flow, lines, plan) = faulty_flow();
        let report = inspect_flow(&flow, &lines, &plan);
        assert!(!report.is_sound());
        let mut seen = [false; 7];
        for fault in report.faults() {
            let index = match fault {
                FlowFault::RegionsDoNotPartition { .. } => 0,
                FlowFault::RegionIsEmpty { .. } => 1,
                FlowFault::RegionExtentDisagrees { .. } => 2,
                FlowFault::RegionOverflowsWithRoomToBreak { .. } => 3,
                FlowFault::RegionSpansAForcedBreak { .. } => 4,
                FlowFault::PlacedDisagreesWithTheRegions { .. } => 5,
                FlowFault::RegionOfferDisagreesWithThePlan { .. } => 6,
            };
            seen[index] = true;
        }
        assert!(
            seen.iter().all(|found| *found),
            "the fixture reaches {seen:?} of the seven faults:\n{report}"
        );

        let printed = report.to_string();
        for (ordinal, fault) in report.faults().iter().enumerate() {
            let rendered = fault.to_string();
            assert!(
                !rendered.is_empty(),
                "fault {ordinal} renders as nothing at all"
            );
            assert!(
                rendered.contains("region") || rendered.contains("line"),
                "fault {ordinal} says neither which region nor which line: {rendered}"
            );
            assert!(!rendered.contains('\n'), "{rendered} is more than one line");
            assert!(printed.contains(&rendered), "{rendered} is not printed");
        }
        assert!(
            printed.len() > report.faults().len(),
            "the report is shorter than one character per fault: {printed}"
        );
    }

    #[test]
    fn a_flow_the_search_produced_is_sound_and_says_so() {
        let lines = vec![
            FlowLine::new(0..3, BlockExtent::from_units(1_000), 0).expect("a line"),
            FlowLine::new(3..6, BlockExtent::from_units(1_000), 0).expect("a line"),
            FlowLine::new(6..9, BlockExtent::from_units(1_000), 1).expect("a line"),
        ];
        let plan = RegionPlan::builder(BlockExtent::from_units(2_000))
            .build()
            .expect("a plan");
        let flowed = crate::region::flow(&lines, &plan).expect("a budget this small suffices");
        let report = inspect_flow(&flowed, &lines, &plan);
        assert!(report.is_sound(), "{report}");
        assert_eq!(report.faults(), []);
        assert_eq!(report.to_string(), "the flow is sound");
    }

    /// A region that overflows while holding exactly one line is not a fault.
    ///
    /// It is the case `layout.region-overfull` reports instead: a line taller than any
    /// region the plan offers has to go somewhere, and composition never refuses.
    #[test]
    fn one_line_taller_than_its_region_is_reported_rather_than_faulted() {
        let lines = vec![FlowLine::new(0..3, BlockExtent::from_units(4_000), 0).expect("a line")];
        let plan = RegionPlan::builder(BlockExtent::from_units(1_000))
            .build()
            .expect("a plan");
        let flowed = crate::region::flow(&lines, &plan).expect("one line is one arrangement");
        assert!(inspect_flow(&flowed, &lines, &plan).is_sound());
        assert_eq!(flowed.diagnostics().len(), 1);
    }

    #[test]
    fn every_fault_names_itself_and_says_where_it_belongs() {
        for fault in every_fault() {
            let rendered = fault.to_string();
            assert!(rendered.contains(fault.kind()), "{rendered}");
            match fault.line() {
                Some(_) => assert!(rendered.starts_with('L'), "{rendered}"),
                None => assert!(rendered.starts_with("P   "), "{rendered}"),
            }
        }
    }

    #[test]
    fn a_report_reads_as_a_list_of_places() {
        let sound = Report::default();
        assert!(sound.is_sound());
        assert_eq!(sound.to_string(), "sound");
        let mut report = Report::default();
        report.note(Fault::CoverageStartsLate { observed: 3 });
        report.note(Fault::ClusterAdvanceIsNegative {
            line: 1,
            cluster: 0,
            advance: InlineExtent::from_units(-1),
        });
        assert!(!report.is_sound());
        assert_eq!(report.faults().len(), 2);
        assert_eq!(
            report.to_string(),
            "P   coverage-starts-late; L01 cluster-advance-is-negative"
        );
    }

    /// Every layout this crate composes must be sound.
    /// If an invariant were wrong about the composer rather than about the layout, this is where it shows — before it reaches a fuzz target as an assertion.
    #[test]
    fn every_composed_layout_is_sound() {
        let cases = [
            ("plain", paragraph("日本語の組版、その理由。", 7_680)),
            ("one-line", paragraph("組版", 20_000)),
            ("tight", paragraph("日本語、その組版。", 2_560)),
            ("single-cluster-lines", paragraph("組版技術", 1_000)),
            ("punctuation", paragraph("「組版」、その。", 5_120)),
        ];
        let styles = [
            Style::jlreq_2020(),
            Style::book_2020(),
            Style::magazine_2020(),
            Style::newspaper_2020(),
            Style::jis_reading_2020(),
        ];
        for (name, paragraph) in &cases {
            for style in &styles {
                let composed = crate::compose(paragraph, style).expect("the fixture composes");
                let report = inspect(&composed, paragraph);
                assert!(report.is_sound(), "{name}: {report}");
            }
        }
    }

    #[test]
    fn every_composed_vertical_layout_is_sound() {
        let source = "日本語の組版、その理由。";
        let paragraph = Paragraph::builder(shaped(source), InlineExtent::from_units(5_120))
            .breaks(
                source
                    .char_indices()
                    .skip(1)
                    .map(|(offset, _)| Break::allowed(offset)),
            )
            .writing_mode(WritingMode::VerticalRl)
            .build()
            .expect("a vertical paragraph builds");
        let composed = crate::compose(&paragraph, &Style::jlreq_2020()).expect("it composes");
        let report = inspect(&composed, &paragraph);
        assert!(report.is_sound(), "{report}");
        assert!(composed.lines().len() > 1, "the case must reach two lines");
    }

    #[test]
    fn a_layout_that_drops_input_is_not_sound() {
        let paragraph = paragraph("日本語", 20_000);
        let truncated = layout(vec![line(0..3, BlockOffset::zero())], Vec::new());
        let report = inspect(&truncated, &paragraph);
        assert_eq!(
            report.faults().first().map(Fault::kind),
            Some("coverage-ends-early")
        );
    }

    #[test]
    fn a_layout_that_starts_late_or_leaves_a_gap_is_not_sound() {
        let paragraph = paragraph("日本語", 20_000);
        let gapped = layout(
            vec![
                line(3..6, BlockOffset::zero()),
                line(9..9, BlockOffset::from_units(1_000)),
            ],
            Vec::new(),
        );
        let report = inspect(&gapped, &paragraph);
        let kinds: Vec<_> = report.faults().iter().map(Fault::kind).collect();
        assert_eq!(kinds, ["coverage-starts-late", "lines-do-not-meet"]);
    }

    #[test]
    fn an_inverted_line_range_does_not_cascade_into_the_next_line() {
        let paragraph = paragraph("日本語", 20_000);
        let backwards = Range { start: 6, end: 3 };
        let inverted = layout(
            vec![
                line(backwards, BlockOffset::zero()),
                line(3..9, BlockOffset::from_units(1_000)),
            ],
            Vec::new(),
        );
        let report = inspect(&inverted, &paragraph);
        let kinds: Vec<_> = report.faults().iter().map(Fault::kind).collect();
        assert_eq!(kinds, ["coverage-starts-late", "line-range-is-inverted"]);
    }

    #[test]
    fn a_placement_outside_its_line_is_not_sound() {
        let paragraph = paragraph("日本語", 20_000);
        let mut only = line(0..9, BlockOffset::zero());
        only.clusters = vec![placement(0..30)];
        let report = inspect(&layout(vec![only], Vec::new()), &paragraph);
        assert_eq!(
            report.faults().first().map(Fault::kind),
            Some("cluster-escapes-its-line")
        );
    }

    #[test]
    fn an_unexplained_orientation_or_a_backwards_advance_is_not_sound() {
        let source = "日本語";
        let paragraph = Paragraph::builder(shaped(source), InlineExtent::from_units(20_000))
            .writing_mode(WritingMode::VerticalRl)
            .build()
            .expect("a vertical paragraph builds");
        let mut only = line(0..9, BlockOffset::zero());
        let mut backwards = placement(0..3);
        backwards.advance = InlineExtent::from_units(-1);
        only.clusters = vec![placement(3..6), backwards];
        let report = inspect(&layout(vec![only], Vec::new()), &paragraph);
        let kinds: Vec<_> = report.faults().iter().map(Fault::kind).collect();
        assert_eq!(
            kinds,
            [
                "cluster-orientation-unexplained",
                "cluster-orientation-unexplained",
                "cluster-advance-is-negative"
            ]
        );
    }

    #[test]
    fn a_placement_attributed_to_nothing_is_not_sound() {
        let paragraph = paragraph("日本語", 20_000);
        assert_eq!(paragraph.text().clusters().len(), 3);
        let mut only = line(0..9, BlockOffset::zero());
        let mut stray = placement(0..3);
        stray.origin = PlacementOrigin::Cluster(9);
        let mut orphan = placement(3..6);
        orphan.origin = PlacementOrigin::Construct(0);
        only.clusters = vec![stray, orphan];
        let report = inspect(&layout(vec![only], Vec::new()), &paragraph);
        let kinds: Vec<_> = report.faults().iter().map(Fault::kind).collect();
        assert_eq!(
            kinds,
            ["placement-names-nothing", "placement-names-nothing"]
        );
    }

    /// The one subtraction this library makes from a caller's own number has to be witnessed, not merely stated: a trim naming a cluster the line does not carry, and a trim citing a sentence that states no conditional space.
    #[test]
    fn a_trim_that_names_nothing_or_states_nothing_is_not_sound() {
        let paragraph = paragraph("日本語", 20_000);
        let mut only = line(0..9, BlockOffset::zero());
        only.trims = vec![
            Trim {
                cluster: 9,
                amount: InlineExtent::from_units(500),
                side: TrimSide::After,
                jlreq: rule_address::SECTION_3_1_2,
            },
            Trim {
                cluster: 0,
                amount: InlineExtent::zero(),
                side: TrimSide::Before,
                jlreq: rule_address::SECTION_3_1_2,
            },
            Trim {
                cluster: 1,
                amount: InlineExtent::from_units(500),
                side: TrimSide::After,
                jlreq: rule_address::SECTION_3_8_1,
            },
        ];
        let report = inspect(&layout(vec![only], Vec::new()), &paragraph);
        let kinds: Vec<_> = report.faults().iter().map(Fault::kind).collect();
        assert_eq!(
            kinds,
            [
                "trim-names-no-cluster-on-the-line",
                "trim-is-not-stated-by-section-3-1-2",
                "trim-is-not-stated-by-section-3-1-2",
            ]
        );
    }

    /// A Table 1 cell is the second form §3.1.2's amounts are stated in, and it is accepted; a coordinate that is not a class pair is not.
    #[test]
    fn a_table_one_cell_states_a_trim_and_a_malformed_one_does_not() {
        assert!(states_a_trim(rule_address::SECTION_3_1_2));
        assert!(states_a_trim(rule_address::table_cell(
            rule_address::TABLE_1,
            5,
            5
        )));
        assert!(states_a_trim(rule_address::table_cell(
            rule_address::TABLE_1,
            30,
            1
        )));
        assert!(states_a_trim(rule_address::table_cell(
            rule_address::TABLE_1,
            1,
            30
        )));
        assert!(!states_a_trim(rule_address::table_cell(
            rule_address::TABLE_1,
            0,
            5
        )));
        assert!(!states_a_trim(rule_address::SECTION_C));
    }

    #[test]
    fn a_negative_extent_is_not_sound() {
        let paragraph = paragraph("日本語", 20_000);
        let mut only = line(0..9, BlockOffset::zero());
        only.inline_extent = InlineExtent::from_units(-1);
        let report = inspect(&layout(vec![only], Vec::new()), &paragraph);
        assert_eq!(
            report.faults().first().map(Fault::kind),
            Some("extent-is-negative")
        );
    }

    #[test]
    fn a_reversing_progression_and_a_stray_diagnostic_are_not_sound() {
        let paragraph = paragraph("日本語", 20_000);
        let zigzag = layout(
            vec![
                line(0..3, BlockOffset::zero()),
                line(3..6, BlockOffset::from_units(1_000)),
                line(6..9, BlockOffset::zero()),
            ],
            vec![Diagnostic {
                code: DiagnosticCode::Overfull,
                severity: Severity::Warning,
                range: Some(0..40),
            }],
        );
        let report = inspect(&zigzag, &paragraph);
        let kinds: Vec<_> = report.faults().iter().map(Fault::kind).collect();
        assert_eq!(
            kinds,
            [
                "block-progression-reverses",
                "diagnostic-escapes-the-source"
            ]
        );
    }

    #[test]
    fn a_zero_progression_step_does_not_reset_the_direction() {
        let paragraph = paragraph("日本語", 20_000);
        let layout = layout(
            vec![
                line(0..3, BlockOffset::zero()),
                line(3..6, BlockOffset::from_units(1_000)),
                line(6..6, BlockOffset::from_units(1_000)),
                line(6..9, BlockOffset::zero()),
            ],
            Vec::new(),
        );
        let report = inspect(&layout, &paragraph);
        assert!(
            report
                .faults()
                .iter()
                .any(|fault| matches!(fault, Fault::BlockProgressionReverses { line: 3, .. }))
        );
    }

    #[test]
    fn an_attachment_naming_no_construct_is_not_sound() {
        let paragraph = paragraph("日本語", 20_000);
        assert_eq!(paragraph.constructs(), []);
        let mut only = line(0..9, BlockOffset::zero());
        only.attachments = vec![attachment(7, 0..3), attachment(8, 0..3)];
        let report = inspect(&layout(vec![only], Vec::new()), &paragraph);
        assert_eq!(
            report.faults().iter().map(Fault::kind).collect::<Vec<_>>(),
            [
                "attachment-names-no-construct",
                "attachment-names-no-construct"
            ]
        );
    }

    #[test]
    fn enclosure_accepts_empty_edges_and_rejects_inversion() {
        assert!(encloses(&(0..9), &(0..0)));
        assert!(encloses(&(0..9), &(9..9)));
        assert!(!encloses(&(0..9), &Range { start: 6, end: 3 }));
    }

    /// An attachment's range indexes the annotation stream, so a ruby whose annotation is six bytes long may claim at most six.
    /// A warichu carries no stream at all, so its attachments — repeated marks — must claim nothing.
    #[test]
    fn an_attachment_outside_its_annotation_stream_is_not_sound() {
        let ruby = crate::construct::Ruby::new(
            crate::construct::RubyKind::Group,
            0..3,
            shaped("かな"),
            [crate::construct::RubyRun::new(0..3, 0..6)],
        )
        .expect("a group ruby over one cluster builds");
        let annotated = Paragraph::builder(shaped("日本語"), InlineExtent::from_units(20_000))
            .constructs([crate::construct::Construct::ruby(ruby)])
            .build()
            .expect("a paragraph with one ruby builds");
        let mut only = line(0..9, BlockOffset::zero());
        only.attachments = vec![attachment(0, 0..6)];
        assert!(
            inspect(&layout(vec![only.clone()], Vec::new()), &annotated).is_sound(),
            "six bytes of a six-byte annotation is in bounds"
        );
        only.attachments = vec![attachment(0, 0..9)];
        let report = inspect(&layout(vec![only], Vec::new()), &annotated);
        assert_eq!(
            report.faults().first().map(Fault::kind),
            Some("attachment-escapes-its-annotation")
        );

        let unannotated = Paragraph::builder(shaped("日本語"), InlineExtent::from_units(20_000))
            .constructs([crate::construct::Construct::warichu(0..6)])
            .build()
            .expect("a paragraph with one warichu builds");
        let mut bare = line(0..9, BlockOffset::zero());
        bare.attachments = vec![attachment(0, 0..3)];
        let bare_report = inspect(&layout(vec![bare], Vec::new()), &unannotated);
        assert_eq!(
            bare_report.faults().first().map(Fault::kind),
            Some("attachment-escapes-its-annotation")
        );
    }

    #[test]
    fn an_attachment_requires_a_nonempty_base_inside_its_line_and_construct() {
        let ruby = crate::construct::Ruby::new(
            crate::construct::RubyKind::Group,
            0..6,
            shaped("かな"),
            [crate::construct::RubyRun::new(0..6, 0..6)],
        )
        .expect("valid group ruby");
        let paragraph = Paragraph::builder(shaped("日本語"), InlineExtent::from_units(20_000))
            .constructs([crate::construct::Construct::ruby(ruby)])
            .build()
            .expect("valid base provenance fixture");
        for (range, base) in [
            (0..9, 0..0),
            (0..9, Range { start: 6, end: 3 }),
            (0..9, 0..9),
            (0..9, 1..3),
            (0..3, 3..6),
        ] {
            let mut only = line(range, BlockOffset::zero());
            let mut mark = attachment(0, 0..6);
            mark.base_range = base.clone();
            only.attachments.push(mark);
            let mut report = Report::default();
            check_line(0, &only, &paragraph, &mut report);
            assert!(
                report
                    .faults()
                    .iter()
                    .any(|fault| fault.kind() == "attachment-escapes-its-base"),
                "invalid base {base:?}: {report}"
            );
        }
    }

    /// Zero is not negative, a range that ends exactly at the source has not escaped it, and the first line has no predecessor to meet.
    ///
    /// Every comparison below survived a mutation that moved it by one — `<` to `<=`, `>` to `>=` — because the corpus only ever asks them well away from their edge.
    /// Each of these is one step from a fault and must not be one.
    #[test]
    fn the_edge_of_every_comparison_is_sound() {
        let mut flush = line(0..3, BlockOffset::zero());
        flush.inline_extent = InlineExtent::zero();

        flush.block_extent = BlockExtent::from_units(1_000);
        flush.clusters = vec![ClusterPlacement {
            advance: InlineExtent::zero(),
            ..placement(0..3)
        }];

        flush.attachments = vec![attachment(0, 0..0)];
        let source = shaped("あ");
        let paragraph = Paragraph::builder(source, InlineExtent::from_units(1_000))
            .constructs([crate::construct::Construct::emphasis_dots(0..3, '・')])
            .build()
            .expect("a one-cluster paragraph builds");
        let report = inspect(
            &layout(
                vec![flush],
                vec![Diagnostic {
                    code: DiagnosticCode::Overfull,
                    severity: Severity::Warning,
                    range: Some(0..3),
                }],
            ),
            &paragraph,
        );
        assert!(report.is_sound(), "{report}");
    }

    /// A layout with no lines at all still has to answer for the source.
    ///
    /// `Layout` is publicly constructible, so `inspect` can be handed a default one beside a paragraph that holds text — and it called that sound, which is the one answer a layout covering none of its input cannot give.
    /// An empty source is the case where nothing is owed and nothing is said.
    #[test]
    fn a_layout_with_no_lines_still_answers_for_the_source() {
        let report = inspect(&Layout::empty(), &paragraph("あい", 2_000));
        assert_eq!(
            report.faults(),
            [Fault::CoverageEndsEarly {
                observed: 0,
                source: 6,
            }]
        );
        assert!(inspect(&Layout::empty(), &paragraph("", 2_000)).is_sound());
    }

    /// And one step the other way is a fault, so the comparisons are not simply always true either.
    #[test]
    fn one_step_past_each_edge_is_reported() {
        let mut negative = line(0..3, BlockOffset::zero());
        negative.inline_extent = InlineExtent::from_units(-1);
        let paragraph = Paragraph::builder(shaped("あ"), InlineExtent::from_units(1_000))
            .build()
            .expect("a one-cluster paragraph builds");
        let faults = inspect(&layout(vec![negative], Vec::new()), &paragraph);
        assert!(
            faults
                .faults()
                .iter()
                .any(|fault| matches!(fault, Fault::ExtentIsNegative { .. })),
            "{faults}"
        );

        let mut advancing = line(0..3, BlockOffset::zero());
        advancing.clusters = vec![ClusterPlacement {
            advance: InlineExtent::from_units(-1),
            ..placement(0..3)
        }];
        let advancing_faults = inspect(&layout(vec![advancing], Vec::new()), &paragraph);
        assert!(
            advancing_faults
                .faults()
                .iter()
                .any(|fault| matches!(fault, Fault::ClusterAdvanceIsNegative { .. })),
            "{advancing_faults}"
        );

        let escaping = layout(
            vec![line(0..3, BlockOffset::zero())],
            vec![Diagnostic {
                code: DiagnosticCode::Overfull,
                severity: Severity::Warning,
                range: Some(0..4),
            }],
        );
        let escaping_faults = inspect(&escaping, &paragraph);
        assert!(
            escaping_faults
                .faults()
                .iter()
                .any(|fault| matches!(fault, Fault::DiagnosticEscapesTheSource { .. })),
            "{escaping_faults}"
        );
    }
}
