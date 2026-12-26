// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What must be true of the physical coordinates this crate returns.
//!
//! [`jlreq_core::verify`] answers the same question one layer down, about the composer's logical layout.
//! This one is about the geometry a renderer is handed: whether the cells a glyph is drawn into, the cells hit testing measures against, and the cells carets and selections are cut from are the same cells.
//!
//! It exists because nothing else in this workspace compared one physical answer against another.
//! The trace channel records the composer's reasoning and the core's checker holds the logical layout together, but every rectangle the facade derives from them was only ever returned.
//! Three defects lived in that gap: a class boundary's shared conditional space was counted twice; the two halves of a tate-chu-yoko run — which share one inline coordinate — were advanced past each other; and that run's members were mapped onto the page from their own upright orientation rather than the paragraph's, which placed them clear of the column.
//! All three moved drawn text away from the layout that hit testing was still using.
//!
//! It reports rather than panics, for the reason [`jlreq_core::verify`] gives:
//! an invariant is a typed value the caller decides what to do with.
//! A test asserts on the report, a fuzz target prints it, an editor could refuse to draw and say why.
//!
//! ```no_run
//! # fn check(layout: &jlreq::TextLayout) {
//! let report = jlreq::verify::inspect(layout);
//! assert!(report.is_sound(), "{report}");
//! # }
//! ```
//!
//! The coordinate system these statements are about is written down in `docs/design/geometry.md`.
//!
//! Cost: the structural statements are linear in glyphs, but the two interaction statements ask [`TextLayout::hit_test`] and [`TextLayout::caret_rect`] once per glyph and per line edge, and each of those scans the layout; the hit-test statement also asks each cell whether any other cell in the layout holds its middle, which is a second pass of the same shape.
//! Checking a very large layout is therefore quadratic.
//! It is a diagnostic, not a step in laying text out, and sorting the cells to make that one pass near-linear would not change the class the other two set.

use core::fmt;
use std::ops::Range;

use crate::result::{GlyphPlacement, Rect, TextLayout, TextLine};
use crate::units::{raw_block_extent, raw_difference, raw_inline_extent, raw_sum};
use crate::{Affinity, Point, WritingMode};

/// One way a layout's geometry failed to agree with itself.
///
/// Every variant that belongs to a line names it, so a report reads as a list of places rather than a list of complaints.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Fault {
    /// A body glyph's [`GlyphPlacement::cell_bounds`] leaves its line along the **block** axis — above or below the line in horizontal writing, left or right of the column in vertical.
    ///
    /// This is the axis a line does not negotiate: its block extent is what the composer reserved, and the next line begins where it ends, so a cell past that edge is a cell drawn onto a neighbor.
    /// The measure is the other axis and has its own statement, because it has exemptions this one does not.
    ///
    /// Compared against the line's own composed box, never against [`TextLine::bounds`](crate::TextLine::bounds): `bounds` is defined as the union of the very cells it would be asked about, so a check against it can have no witness, which `docs/design/invariants.md` rules out.
    CellEscapesItsLine {
        /// The line ordinal.
        line: usize,
        /// The bytes the glyph is attributed to.
        range: Range<usize>,
    },
    /// A body glyph sits outside its line's own measure — the **inline** axis —
    /// with a glyph after it that fits, and no `layout.overfull` diagnostic to account for it.
    ///
    /// Two things legitimately pass the measure.
    /// A line may hold more than it fits, which the diagnostic reports; and the line's own tail may sit past it — JLReq's `ぶら下げ` hangs a full stop or a comma, and the composer collapses the advance of whatever falls at the line edge after it, so a line ending `", "` draws two cells that [`TextLine::inline_extent`](crate::TextLine::inline_extent) does not count.
    /// The exemption is therefore the trailing *run*, not the last cell —
    /// and the leading run alongside it, for a line whose cells overrun its own account of itself at both ends, which [ADR 0032](https://github.com/34dipity/jlreq/blob/main/docs/adr/0032-a-forced-break-leaves-a-line-that-under-reports-itself.md) records and says is fitted rather than derived.
    ///
    /// None of that excuses an **interior** cell — one with a fitting cell on each side of it — which is a line silently holding more than it says it does.
    CellEscapesTheMeasureSilently {
        /// The line ordinal.
        line: usize,
        /// The bytes the glyph is attributed to.
        range: Range<usize>,
    },
    /// An annotation's cell overlaps the body text it annotates on the block axis, instead of standing beside it.
    AnnotationOverlapsItsBase {
        /// The line ordinal.
        line: usize,
        /// The bytes the annotation is attributed to.
        range: Range<usize>,
    },
    /// An annotation's cell overlaps the body text of a **different** line.
    ///
    /// Standing beside its own base is what an annotation is for; standing on the line before it is ruby printed over somebody else's characters.
    /// [`AnnotationOverlapsItsBase`](Self::AnnotationOverlapsItsBase) cannot see this — it compares an annotation against its own line only — which is why a layout that does it reported itself sound until this existed.
    AnnotationOverlapsAnotherLine {
        /// The line the annotation belongs to.
        line: usize,
        /// The line whose body text it landed on.
        other: usize,
        /// The bytes the annotation is attributed to.
        range: Range<usize>,
    },
    /// Two consecutive lines occupy the same block-axis coordinates.
    LinesOverlap {
        /// The later line.
        line: usize,
    },
    /// Lines changed the direction they progress in partway down the layout.
    BlockProgressionReverses {
        /// The line whose origin broke the run.
        line: usize,
        /// The direction the lines before it established, as a sign.
        established: i32,
        /// The step it took instead.
        observed: i32,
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
    /// Two consecutive lines leave a gap in the source or claim it twice.
    LinesDoNotMeet {
        /// The later line.
        line: usize,
        /// Where the previous line ended.
        previous_end: usize,
        /// Where this one starts.
        observed_start: usize,
    },
    /// A caret rectangle stands on none of the layout's lines.
    ///
    /// It is not required to stand on the line that holds its offset: at a wrap the two [`Affinity`] answers deliberately name different lines.
    /// What must hold is that it stands on one of them — and that there is one at all,
    /// since every offset asked is a line edge the layout named itself.
    ///
    /// The weaker of this module's statements, and deliberately so.
    /// [`TextLayout::caret_rect`](crate::TextLayout::caret_rect) builds the caret from a cell of the line it found it on, and a line's `bounds` contain its cells, so today only the missing-caret half can fail.
    /// It is kept rather than reduced to a unit test because the two halves are reached through `caret_rect`'s own search, affinity and bidi handling rather than through the fields it is compared against — a caret that stopped being derived from a cell would be caught here and nowhere else.
    CaretStandsOnNoLine {
        /// The byte offset asked for.
        offset: usize,
        /// Whether the caret was asked for upstream of that offset.
        upstream: bool,
    },
    /// A hit test in the middle of a glyph's own cell answered with bytes outside that glyph.
    ///
    /// Asked only of a cell whose interior no other cell in the layout intersects.
    /// A cell is one em along the inline axis while an advance is whatever the font says, so cells overlap by construction, and where two of them hold a point there is no single owner to demand — which of them answers is [`TextLayout::hit_test`]'s tie-break, stated by its own tests.
    /// [ADR 0032](https://github.com/34dipity/jlreq/blob/main/docs/adr/0032-a-forced-break-leaves-a-line-that-under-reports-itself.md) records the bound.
    HitTestMissesItsOwnCell {
        /// The line ordinal.
        line: usize,
        /// The bytes the glyph is attributed to.
        range: Range<usize>,
        /// The offset the hit test answered with.
        answered: usize,
    },
}

impl Fault {
    /// The stable name of this kind of fault.
    ///
    /// There is no wildcard arm: a new [`Fault`] does not compile until it is named here.
    /// That is the frozen-projection requirement of [ADR 0012](https://github.com/34dipity/jlreq/blob/main/docs/adr/0012-outcome-and-detail-compatibility.md) met by the compiler rather than by review, the same way [`jlreq_core::verify::Fault`] and [`jlreq_core::trace::Fact`] meet it.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match *self {
            Self::CellEscapesItsLine { .. } => "cell-escapes-its-line",
            Self::CellEscapesTheMeasureSilently { .. } => "cell-escapes-the-measure-silently",
            Self::AnnotationOverlapsItsBase { .. } => "annotation-overlaps-its-base",
            Self::AnnotationOverlapsAnotherLine { .. } => "annotation-overlaps-another-line",
            Self::LinesOverlap { .. } => "lines-overlap",
            Self::BlockProgressionReverses { .. } => "block-progression-reverses",
            Self::CoverageStartsLate { .. } => "coverage-starts-late",
            Self::CoverageEndsEarly { .. } => "coverage-ends-early",
            Self::LinesDoNotMeet { .. } => "lines-do-not-meet",
            Self::CaretStandsOnNoLine { .. } => "caret-stands-on-no-line",
            Self::HitTestMissesItsOwnCell { .. } => "hit-test-misses-its-own-cell",
        }
    }

    /// The line this fault belongs to, where one does.
    ///
    /// There is no wildcard arm, for the same reason [`Fault::kind`] has none.
    #[must_use]
    pub const fn line(&self) -> Option<usize> {
        match *self {
            Self::LinesOverlap { line }
            | Self::BlockProgressionReverses { line, .. }
            | Self::LinesDoNotMeet { line, .. }
            | Self::CellEscapesItsLine { line, .. }
            | Self::CellEscapesTheMeasureSilently { line, .. }
            | Self::AnnotationOverlapsItsBase { line, .. }
            | Self::AnnotationOverlapsAnotherLine { line, .. }
            | Self::HitTestMissesItsOwnCell { line, .. } => Some(line),
            Self::CoverageStartsLate { .. }
            | Self::CoverageEndsEarly { .. }
            | Self::CaretStandsOnNoLine { .. } => None,
        }
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.kind())?;
        if let Some(line) = self.line() {
            write!(formatter, " on line {line}")?;
        }
        match self {
            Self::CellEscapesItsLine { range, .. }
            | Self::CellEscapesTheMeasureSilently { range, .. }
            | Self::AnnotationOverlapsItsBase { range, .. } => {
                write!(formatter, " at bytes {}..{}", range.start, range.end)
            },
            Self::AnnotationOverlapsAnotherLine { other, range, .. } => write!(
                formatter,
                " at bytes {}..{}, over line {other}",
                range.start, range.end
            ),
            Self::HitTestMissesItsOwnCell {
                range, answered, ..
            } => write!(
                formatter,
                " at bytes {}..{}, answered {answered}",
                range.start, range.end
            ),
            Self::CaretStandsOnNoLine { offset, upstream } => {
                let affinity = if *upstream { "upstream" } else { "downstream" };
                write!(formatter, " at offset {offset} ({affinity})")
            },
            Self::BlockProgressionReverses {
                established,
                observed,
                ..
            } => write!(
                formatter,
                ": established {established}, observed {observed}"
            ),
            Self::CoverageStartsLate { observed } => write!(formatter, " at {observed}"),
            Self::CoverageEndsEarly { observed, source } => {
                write!(formatter, ": ended {observed} of {source}")
            },
            Self::LinesDoNotMeet {
                previous_end,
                observed_start,
                ..
            } => write!(formatter, ": {previous_end} then {observed_start}"),
            Self::LinesOverlap { .. } => Ok(()),
        }
    }
}

/// Everything that was not true of one layout's geometry.
///
/// An empty report is the answer a caller wants, and [`Report::is_sound`] says so without making them count.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Report {
    faults: Vec<Fault>,
}

impl Report {
    /// Whether the layout satisfied every invariant this release checks.
    #[must_use]
    pub const fn is_sound(&self) -> bool {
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

impl fmt::Display for Report {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.faults.is_empty() {
            return formatter.write_str("sound");
        }
        writeln!(formatter, "{} geometric fault(s):", self.faults.len())?;
        for fault in &self.faults {
            writeln!(formatter, "  {fault}")?;
        }
        Ok(())
    }
}

/// Check one layout's physical geometry against itself.
///
/// The layout is enough on its own: it owns its source, its lines, its glyphs,
/// and the diagnostics that excuse a line from its measure.
#[must_use]
pub fn inspect(layout: &TextLayout) -> Report {
    let mut report = Report::default();
    check_coverage(layout, &mut report);
    check_progression(layout, &mut report);

    let overfull: Vec<Range<usize>> = layout
        .diagnostics()
        .iter()
        .filter(|diagnostic| diagnostic.code() == "layout.overfull")
        .filter_map(crate::Diagnostic::range)
        .collect();

    let mode = layout.writing_mode();

    let bases: Vec<Option<Rect>> = layout.lines().iter().map(body_glyphs).collect();
    let inspection = GeometryInspection {
        layout,
        mode,
        overfull: &overfull,
        bases: &bases,
    };
    let mut previous_body: Option<Rect> = None;
    for (ordinal, line) in layout.lines().iter().enumerate() {
        let body = body_cell(line);
        check_line(line, body, &inspection, &mut report);
        check_annotations_against_other_lines(line, ordinal, &inspection, &mut report);
        if let Some(previous) = previous_body
            && let Some(prior) = ordinal.checked_sub(1)
            && cells_overlap(layout, (prior, previous), (ordinal, body))
        {
            report.note(Fault::LinesOverlap { line: line.index() });
        }
        previous_body = Some(body);
    }

    check_carets(layout, &mut report);
    check_hit_tests(layout, mode, &mut report);
    report
}

/// The lines partition the whole document source.
/// The core states this one paragraph at a time; only the facade can state it for the document, because only the facade split the paragraphs.
fn check_coverage(layout: &TextLayout, report: &mut Report) {
    let Some(first) = layout.lines_in_source_order().next() else {
        return;
    };
    if first.range().start != 0 {
        report.note(Fault::CoverageStartsLate {
            observed: first.range().start,
        });
    }
    let mut previous_end = first.range().start;
    for line in layout.lines_in_source_order() {
        let range = line.range();
        if range.start != previous_end && !is_paragraph_separator(layout, previous_end..range.start)
        {
            report.note(Fault::LinesDoNotMeet {
                line: line.index(),
                previous_end,
                observed_start: range.start,
            });
        }
        previous_end = range.end;
    }
    let source = layout.source().len();
    if previous_end != source {
        report.note(Fault::CoverageEndsEarly {
            observed: previous_end,
            source,
        });
    }
}

/// The one thing allowed to sit between two lines and belong to neither.
///
/// The core states its coverage invariant over a single paragraph, where no such byte exists.
/// The facade split the paragraphs, so the bytes it split them *at* are exactly the gap it is allowed to leave — and only those.
/// A separator dropped anywhere else is input the layout silently lost.
fn is_paragraph_separator(layout: &TextLayout, gap: Range<usize>) -> bool {
    let Some(text) = layout.source().get(gap) else {
        return false;
    };
    matches!(
        text,
        "\n" | "\r" | "\r\n" | "\u{b}" | "\u{c}" | "\u{85}" | "\u{2028}" | "\u{2029}"
    )
}

/// Body lines and inline heading lines advance in the same direction within a column.
/// The first body line can start above the last line of a cut-in heading.
fn check_progression(layout: &TextLayout, report: &mut Report) {
    let mode = layout.writing_mode();
    let mut established = 0_i32;
    let mut body = None;
    let mut heading = None;
    let mut parallel = None;
    for (ordinal, line) in layout.lines().iter().enumerate() {
        if layout
            .column_for_line(ordinal)
            .is_some_and(|c| c.lines().start == ordinal)
        {
            established = 0_i32;
            body = None;
            heading = None;
            parallel = None;
        }
        let origin = block_origin(line, mode);
        let last = if in_parallel_area(layout, ordinal) {
            &mut parallel
        } else if shares_body_lines(layout, ordinal) {
            &mut heading
        } else {
            heading = None;
            &mut body
        };
        if let Some(previous) = last.replace(origin) {
            let step = raw_difference(origin, previous);
            let sign = step.signum();
            if sign != 0_i32 {
                if established != 0_i32 && sign != established {
                    report.note(Fault::BlockProgressionReverses {
                        line: line.index(),
                        established,
                        observed: step,
                    });
                }
                established = sign;
            }
        }
    }
}

struct GeometryInspection<'a> {
    layout: &'a TextLayout,
    mode: WritingMode,
    overfull: &'a [Range<usize>],
    bases: &'a [Option<Rect>],
}

fn check_line(
    line: &TextLine,
    body: Rect,
    inspection: &GeometryInspection<'_>,
    report: &mut Report,
) {
    let GeometryInspection { mode, overfull, .. } = *inspection;
    let excused = overfull
        .iter()
        .any(|range| range.start < line.range().end && line.range().start < range.end);

    let mut inline: Vec<(i32, bool)> = line
        .glyphs()
        .iter()
        .filter(|glyph| glyph.annotation().is_none())
        .map(|glyph| {
            let cell = glyph.cell_bounds();
            (inline_start(mode, cell), !within_inline(mode, body, cell))
        })
        .collect();
    inline.sort_unstable_by_key(|(start, _)| *start);
    let escaping = |(_, escapes): &&(i32, bool)| *escapes;

    let trailing = inline
        .iter()
        .rev()
        .take_while(escaping)
        .map(|(start, _)| *start)
        .last();
    let leading = trailing.and_then(|_| {
        inline
            .iter()
            .take_while(escaping)
            .map(|(start, _)| *start)
            .last()
    });

    let base = body_glyphs(line);

    for glyph in line.glyphs() {
        let cell = glyph.cell_bounds();
        if glyph.annotation().is_some() {
            if base.is_some_and(|base| overlaps_block(mode, base, cell)) {
                report.note(Fault::AnnotationOverlapsItsBase {
                    line: line.index(),
                    range: glyph.source_range(),
                });
            }
            continue;
        }

        if !within_block(mode, body, cell) {
            report.note(Fault::CellEscapesItsLine {
                line: line.index(),
                range: glyph.source_range(),
            });
        }
        let start = inline_start(mode, cell);
        if !within_inline(mode, body, cell)
            && !excused
            && leading.is_none_or(|edge| start > edge)
            && trailing.is_none_or(|edge| start < edge)
        {
            report.note(Fault::CellEscapesTheMeasureSilently {
                line: line.index(),
                range: glyph.source_range(),
            });
        }
    }
}

fn same_page(layout: &TextLayout, a: usize, b: usize) -> bool {
    layout.page_for_line(a).map(crate::Page::number)
        == layout.page_for_line(b).map(crate::Page::number)
}

fn shares_body_lines(layout: &TextLayout, index: usize) -> bool {
    !layout.pages().is_empty()
        && layout
            .block_for_line(index)
            .and_then(crate::DocumentBlock::inline_heading)
            .is_some()
}

fn in_parallel_area(layout: &TextLayout, index: usize) -> bool {
    !layout.parallel_notes().is_empty()
        && layout
            .block_for_line(index)
            .and_then(crate::DocumentBlock::parallel_note)
            .is_some()
}

fn cells_overlap(layout: &TextLayout, (a, left): (usize, Rect), (b, right): (usize, Rect)) -> bool {
    if !same_page(layout, a, b) {
        return false;
    }
    if layout.column_for_line(a).map(crate::PageColumn::index)
        == layout.column_for_line(b).map(crate::PageColumn::index)
        && shares_body_lines(layout, a) == shares_body_lines(layout, b)
        && in_parallel_area(layout, a) == in_parallel_area(layout, b)
    {
        return overlaps_block(layout.writing_mode(), left, right);
    }
    overlaps_block(WritingMode::HorizontalTb, left, right)
        && overlaps_block(WritingMode::VerticalRl, left, right)
}

/// Ask one line's annotations whether they landed on anybody else's text.
///
/// Its own line is skipped, by position rather than by the index the line reports, so that the skip cannot widen if those ever stop agreeing: standing beside its base is what an annotation is for, and [`Fault::AnnotationOverlapsItsBase`] is the check that asks about that one.
/// Check the block axis within a column and both axes between columns on one page.
fn check_annotations_against_other_lines(
    line: &TextLine,
    ordinal: usize,
    inspection: &GeometryInspection<'_>,
    report: &mut Report,
) {
    let GeometryInspection { layout, bases, .. } = *inspection;
    for glyph in line.glyphs() {
        if glyph.annotation().is_none() {
            continue;
        }
        let cell = glyph.cell_bounds();
        for (other_ordinal, other) in layout.lines().iter().enumerate() {
            if other_ordinal == ordinal {
                continue;
            }
            let Some(Some(base)) = bases.get(other_ordinal) else {
                continue;
            };
            if cells_overlap(layout, (ordinal, cell), (other_ordinal, *base)) {
                report.note(Fault::AnnotationOverlapsAnotherLine {
                    line: line.index(),
                    other: other.index(),
                    range: glyph.source_range(),
                });
            }
        }
    }
}

fn check_carets(layout: &TextLayout, report: &mut Report) {
    let bounds: Vec<Rect> = layout.lines().iter().map(TextLine::bounds).collect();
    let mode = layout.writing_mode();
    let mut offsets: Vec<usize> = layout
        .lines()
        .iter()
        .flat_map(|line| [line.range().start, line.range().end])
        .collect();
    offsets.sort_unstable();
    offsets.dedup();

    for offset in offsets {
        let mut placed = false;
        for (upstream, affinity) in [(false, Affinity::Downstream), (true, Affinity::Upstream)] {
            let Some(caret) = layout.caret_rect(offset, affinity) else {
                continue;
            };
            placed = true;

            let position = caret_position(caret, mode);
            if !bounds.iter().any(|line| contains(*line, position)) {
                report.note(Fault::CaretStandsOnNoLine { offset, upstream });
            }
        }
        if !placed {
            report.note(Fault::CaretStandsOnNoLine {
                offset,
                upstream: false,
            });
        }
    }
}

/// A click in the middle of what some bytes were drawn into answers with those bytes.
///
/// Two kinds of cell are not asked, and for the same reason: there is no point that belongs to them alone.
/// A cluster the shaper gave no advance -- a combining mark -- has a cell with no interior along the inline axis, and `Rect::contains` includes edges, so every point in it is a point of its neighbor too.
/// Where the mark shares its bytes with a base, the union of the two is asked instead; where it is a cluster of its own, nothing is.
///
/// The question is asked of the **bytes**, not of each glyph.
/// One cluster can shape to several glyphs — a base and a combining mark — and the mark carries no advance, so its cell is a sliver one unit wide whose middle is a point it shares with the cell before it.
/// Asking that sliver where its own middle is asks which of two touching cells owns their common edge, which is a question about `Rect::contains` rather than about the layout.
/// The union of the cells the bytes were drawn into has a middle that belongs to nobody else.
fn check_hit_tests(layout: &TextLayout, mode: WritingMode, report: &mut Report) {
    let mut cells: Vec<(usize, Range<usize>, Rect)> = Vec::new();
    for line in layout.lines() {
        let first = cells.len();
        for glyph in line.glyphs() {
            if glyph.annotation().is_some() {
                continue;
            }
            let range = glyph.source_range();
            let cell = glyph.cell_bounds();
            if let Some((_, _, bounds)) = cells
                .iter_mut()
                .skip(first)
                .find(|(_, seen, _)| *seen == range)
            {
                *bounds = bounds.union(cell);
            } else {
                cells.push((line.index(), range, cell));
            }
        }
    }

    for (position, (line, range, cell)) in cells.iter().enumerate() {
        if inline_size(mode, *cell) <= 1_i32 {
            continue;
        }
        let Some(point) = center(*cell) else {
            continue;
        };

        if cells
            .iter()
            .enumerate()
            .any(|(other, (neighbor, _, bounds))| {
                other != position && same_page(layout, *line, *neighbor) && bounds.contains(point)
            })
        {
            continue;
        }
        let hit = layout
            .page_for_line(*line)
            .and_then(|p| layout.hit_test_on_page(p.number(), point))
            .unwrap_or_else(|| layout.hit_test(point));
        if hit.byte_offset() < range.start || hit.byte_offset() > range.end {
            report.note(Fault::HitTestMissesItsOwnCell {
                line: *line,
                range: range.clone(),
                answered: hit.byte_offset(),
            });
        }
    }
}

/// The union of a line's body glyph cells — its text, rather than the box the composition reserved around it.
/// `None` for a line that holds no text.
fn body_glyphs(line: &TextLine) -> Option<Rect> {
    line.glyphs()
        .iter()
        .filter(|glyph| glyph.annotation().is_none())
        .map(GlyphPlacement::cell_bounds)
        .reduce(Rect::union)
}

/// The rectangle a line's own origin and extents describe, before an annotation widens [`TextLine::bounds`].
const fn body_cell(line: &TextLine) -> Rect {
    let (x, y) = (line.origin().x_26_6(), line.origin().y_26_6());
    let inline = raw_inline_extent(line.inline_extent_fixed());
    let block = raw_block_extent(line.block_extent_fixed());
    match line.writing_mode() {
        WritingMode::VerticalRl => Rect::from_fixed(raw_difference(x, block), y, block, inline),
        WritingMode::HorizontalTb => Rect::from_fixed(x, y, inline, block),
    }
}

const fn block_origin(line: &TextLine, mode: WritingMode) -> i32 {
    match mode {
        WritingMode::VerticalRl => line.origin().x_26_6(),
        WritingMode::HorizontalTb => line.origin().y_26_6(),
    }
}

/// The corner [`GlyphPlacement::origin`] is defined to be.
///
/// The axes are the *paragraph's*, for every cell on the line including a tate-chu-yoko member: the construct changes which way the glyph faces, not which way the column runs.
///
/// This is not a [`Fault`]: both sides are derived from the same fields, so no layout can break it and a check with no possible witness is a guess.
/// It is held by a unit test instead, so that a change to `cell_bounds` cannot end the relationship a renderer relies on without saying so.
#[cfg(test)]
fn cell_corner(glyph: &GlyphPlacement) -> (i32, i32) {
    let (x, y, width, height) = glyph.cell_bounds().as_26_6();
    match glyph.writing_mode() {
        WritingMode::VerticalRl => (raw_sum(x, width), y),
        WritingMode::HorizontalTb => (x, raw_sum(y, height)),
    }
}

const fn caret_position(caret: Rect, mode: WritingMode) -> Rect {
    let (x, y, width, height) = caret.as_26_6();
    match mode {
        WritingMode::VerticalRl => Rect::from_fixed(x, y, width, 0),
        WritingMode::HorizontalTb => Rect::from_fixed(x, y, 0, height),
    }
}

fn center(cell: Rect) -> Option<Point> {
    let (x, y, width, height) = cell.as_26_6();
    Some(Point::from_fixed(
        x.checked_add(width.checked_div(2)?)?,
        y.checked_add(height.checked_div(2)?)?,
    ))
}

/// The two representable edges of a cell on one axis.
#[derive(Clone, Copy)]
struct Interval {
    start: i32,
    end: i32,
}

impl Interval {
    const fn encloses(self, inner: Self) -> bool {
        self.start <= inner.start && inner.end <= self.end
    }

    const fn overlaps(self, other: Self) -> bool {
        self.start < other.end && other.start < self.end
    }
}

/// Return the block interval first and the inline interval second.
const fn axes(mode: WritingMode, cell: Rect) -> (Interval, Interval) {
    let (x, y, width, height) = cell.as_26_6();
    let horizontal = Interval {
        start: x,
        end: raw_sum(x, width),
    };
    let vertical = Interval {
        start: y,
        end: raw_sum(y, height),
    };
    match mode {
        WritingMode::VerticalRl => (horizontal, vertical),
        WritingMode::HorizontalTb => (vertical, horizontal),
    }
}

const fn within_block(mode: WritingMode, outer: Rect, inner: Rect) -> bool {
    axes(mode, outer).0.encloses(axes(mode, inner).0)
}

const fn within_inline(mode: WritingMode, outer: Rect, inner: Rect) -> bool {
    axes(mode, outer).1.encloses(axes(mode, inner).1)
}

const fn contains(outer: Rect, inner: Rect) -> bool {
    within_block(WritingMode::HorizontalTb, outer, inner)
        && within_inline(WritingMode::HorizontalTb, outer, inner)
}

/// How far a cell reaches along the inline axis, whichever axis that is.
const fn inline_size(mode: WritingMode, cell: Rect) -> i32 {
    let (_, _, width, height) = cell.as_26_6();
    match mode {
        WritingMode::VerticalRl => height,
        WritingMode::HorizontalTb => width,
    }
}

/// A cell's coordinate along the inline axis, whichever axis that is.
const fn inline_start(mode: WritingMode, cell: Rect) -> i32 {
    let (x, y, _, _) = cell.as_26_6();
    match mode {
        WritingMode::VerticalRl => y,
        WritingMode::HorizontalTb => x,
    }
}

const fn overlaps_block(mode: WritingMode, left: Rect, right: Rect) -> bool {
    axes(mode, left).0.overlaps(axes(mode, right).0)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::{Fault, Report, cell_corner, inspect};
    use crate::lengths::layout_options;
    use crate::result::{
        AnnotationSource, GlyphPlacement, GlyphTransform, Point, Rect, TextLayout, TextLine,
    };
    use crate::{FontId, FontLibrary, WritingMode};

    const EM: i32 = 1024;

    const fn inline_value(units: i32) -> jlreq_core::InlineExtent {
        jlreq_core::InlineExtent::from_units(units)
    }

    const fn block_value(units: i32) -> jlreq_core::BlockExtent {
        jlreq_core::BlockExtent::from_units(units)
    }

    fn font_id() -> FontId {
        let mut fonts = FontLibrary::new();
        fonts
            .register_font(Arc::<[u8]>::from(font_test_data::NOTO_SANS_JP_CFF))
            .expect("the fixture font parses")
    }

    /// A body glyph filling one em cell whose block-end corner is at `(x, y)`.
    fn glyph(range: std::ops::Range<usize>, x: i32, y: i32) -> GlyphPlacement {
        GlyphPlacement {
            font_id: font_id().into(),
            glyph_id: 1,
            source_range: range,
            annotation: None,
            x,
            y,
            advance_x: EM,
            advance_y: 0,
            offset_x: 0,
            offset_y: 0,
            font_size: block_value(EM),
            inline_size: inline_value(EM),
            variations: Arc::from([]),
            transform: GlyphTransform::Identity,
            bidi_level: 0,
            writing_mode: WritingMode::HorizontalTb,
            construct: None,
        }
    }

    fn line(index: usize, range: std::ops::Range<usize>, glyphs: Vec<GlyphPlacement>) -> TextLine {
        fn coordinate(index: usize) -> i32 {
            i32::try_from(index)
                .expect("the fixture indices fit i32")
                .checked_mul(EM)
                .expect("the fixture coordinates fit the grid")
        }
        let inline_extent = coordinate(glyphs.len());
        let hit_bounds = TextLine::hit_bounds_for(&glyphs);
        TextLine {
            trims: Vec::new(),
            range,
            origin: Point::from_fixed(0, coordinate(index)),
            inline_extent: inline_value(inline_extent),
            block_extent: block_value(EM),
            writing_mode: WritingMode::HorizontalTb,
            glyphs,
            glyphless_cells: Vec::new(),
            hit_bounds,
            index,
            paragraph_index: 0,
            first_in_paragraph: index == 0,
            last_in_paragraph: true,
        }
    }

    fn layout(source: &str, lines: Vec<TextLine>) -> TextLayout {
        TextLayout {
            illustrations: Vec::new(),
            tables: Vec::new(),
            footnotes: Vec::new(),
            sidenotes: Vec::new(),
            parallel_notes: Vec::new(),
            endnotes: Vec::new(),
            source_order: Vec::new(),
            blocks: Vec::new(),
            pages: Vec::new(),
            source: source.to_owned(),
            lines,
            fonts: Vec::new(),
            diagnostics: Vec::new(),
            writing_mode: WritingMode::HorizontalTb,
            options: layout_options(64.0, 16.0).expect("the options are valid"),
        }
    }

    /// Two full-width characters on one line, placed the way this crate places them.
    /// Every witness below breaks exactly one thing about it.
    fn sound_layout() -> TextLayout {
        layout(
            "日本",
            vec![line(0, 0..6, vec![glyph(0..3, 0, EM), glyph(3..6, EM, EM)])],
        )
    }

    fn kinds(report: &Report) -> Vec<&'static str> {
        report.faults().iter().map(Fault::kind).collect()
    }

    fn cell_outside_its_line() -> TextLayout {
        let mut broken = sound_layout();
        broken.lines[0].glyphs[1].y = 10_i32 * EM;
        broken
    }

    /// Three cells and a measure of one, so the fault is an *interior* cell:
    /// the last one past the measure is hanging punctuation and is exempt.
    /// A cell three ems wide in the middle of a three-em measure, with an ordinary cell after it that fits.
    ///
    /// The escape has to be *interior* to be a fault, and in a line whose cells only ever move forward the last cell is the one that escapes first — a trailing run past the measure is the line hanging its tail, which is allowed.
    /// An over-wide cell is the shape that puts an escape behind a cell that fits without reordering anything.
    fn cell_past_the_measure() -> TextLayout {
        let mut wide = glyph(3..6, EM, EM);
        wide.font_size = block_value(3 * EM);
        wide.advance_x = 3_i32 * EM;
        let mut broken = layout(
            "日本語",
            vec![line(
                0,
                0..9,
                vec![glyph(0..3, 0, EM), wide, glyph(6..9, 2 * EM, EM)],
            )],
        );
        broken.lines[0].inline_extent = inline_value(3 * EM);
        broken
    }

    fn annotation_over_its_base() -> TextLayout {
        let mut broken = sound_layout();
        broken.lines[0].glyphs[1].annotation = Some(AnnotationSource::new(0, 0..4));
        broken
    }

    /// Two lines, the second carrying an annotation that stands on the first line's text rather than in the room reserved for it.
    /// This is the shape `docs/adr/0031` records: a ruby drawn on the block-start side of a line whose predecessor reserved nothing for it.
    fn annotation_over_another_line() -> TextLayout {
        let mut broken = layout(
            "日本語版",
            vec![
                line(0, 0..6, vec![glyph(0..3, 0, EM), glyph(3..6, EM, EM)]),
                line(
                    1,
                    6..12,
                    vec![glyph(6..9, 0, 2 * EM), glyph(9..12, EM, 2 * EM)],
                ),
            ],
        );

        let mut annotation = glyph(6..9, 0, EM);
        annotation.font_size = block_value(EM.checked_div(2).unwrap_or_default());
        annotation.annotation = Some(AnnotationSource::new(0, 0..2));
        broken.lines[1].glyphs.push(annotation);
        broken
    }

    fn lines_at_one_place() -> TextLayout {
        let mut broken = layout(
            "日本",
            vec![
                line(0, 0..3, vec![glyph(0..3, 0, EM)]),
                line(1, 3..6, vec![glyph(3..6, 0, 2 * EM)]),
            ],
        );
        broken.lines[1].origin = Point::from_fixed(0, 0);
        broken
    }

    /// Three lines, the third stepping back the way it came.
    fn progression_that_reverses() -> TextLayout {
        let mut broken = layout(
            "日本語",
            vec![
                line(0, 0..3, vec![glyph(0..3, 0, EM)]),
                line(1, 3..6, vec![glyph(3..6, 0, 2 * EM)]),
                line(2, 6..9, vec![glyph(6..9, 0, 3 * EM)]),
            ],
        );
        broken.lines[2].origin = Point::from_fixed(0, -2 * EM);
        broken.lines[2].glyphs[0].y = -EM;
        broken.lines[2].hit_bounds = TextLine::hit_bounds_for(&broken.lines[2].glyphs);
        broken
    }

    fn lines_that_miss_the_source() -> TextLayout {
        layout("日本語", vec![line(0, 3..6, vec![glyph(3..6, 0, EM)])])
    }

    /// A gap between two lines that the source does not hold a separator in.
    fn lines_with_a_gap() -> TextLayout {
        layout(
            "日本語語",
            vec![
                line(0, 0..6, vec![glyph(0..3, 0, EM), glyph(3..6, EM, EM)]),
                line(1, 9..12, vec![glyph(9..12, 0, 2 * EM)]),
            ],
        )
    }

    /// A line whose box reaches across the text of the line after it.
    ///
    /// `hit_test` picks a line before it picks a glyph — nearest [`TextLine::bounds`], earliest wins a tie — so every point in the second line's only cell is answered for out of the first line, with bytes three characters away.
    /// The cell stays inside its own line's box and shares its interior with no other cell, which is what leaves this the only thing wrong here.
    ///
    /// Two cells at one place stood here until `check_hit_tests` stopped judging that shape: cells that overlap have no one owner, and which of them answers is a tie-break rather than a defect.
    fn cell_the_hit_test_cannot_reach() -> TextLayout {
        let mut broken = layout(
            "日本語",
            vec![
                line(0, 0..6, vec![glyph(0..3, 0, EM)]),
                line(1, 6..9, vec![glyph(6..9, EM, EM)]),
            ],
        );
        broken.lines[0].inline_extent = inline_value(3 * EM);
        broken.lines[1].origin = Point::from_fixed(EM, 0);
        broken
    }

    /// A line whose glyph is attributed to bytes the line's own range does not end at: `caret_rect` finds no glyph edge at the line's end and no empty line to fall back to, so neither affinity places a caret there.
    /// A line edge that is not a character boundary, so `caret_rect` refuses it under both affinities and an editor has nowhere to put the cursor.
    ///
    /// It used to be enough to give a line a range longer than its glyphs, but `caret_rect` now answers for an offset no glyph names — a tab is the real case — so the only way left to have no caret at all is an offset that is not addressable.
    /// The lines still partition the source, so this witness breaks the one thing its name says.
    fn line_edge_with_no_caret() -> TextLayout {
        layout(
            "日本語",
            vec![
                line(0, 0..1, vec![glyph(0..3, 0, EM)]),
                line(
                    1,
                    1..9,
                    vec![glyph(3..6, 0, 2 * EM), glyph(6..9, EM, 2 * EM)],
                ),
            ],
        )
    }

    fn witness_layouts() -> Vec<TextLayout> {
        vec![
            cell_outside_its_line(),
            cell_past_the_measure(),
            annotation_over_its_base(),
            annotation_over_another_line(),
            lines_at_one_place(),
            progression_that_reverses(),
            lines_that_miss_the_source(),
            lines_with_a_gap(),
            cell_the_hit_test_cannot_reach(),
            line_edge_with_no_caret(),
        ]
    }

    /// `is_sound` answers in both directions, and the two accessors agree.
    ///
    /// Fifteen assertions in this workspace read `is_sound()` and every one of them reads it in the *true* direction.
    /// A mutation audit is what said so: `replace Report::is_sound -> bool with true` survived the whole facade suite, which means all fifteen would have passed vacuously against a broken one, and the soundness apparatus they rest on would have reported nothing for as long as nobody looked.
    #[test]
    fn an_unsound_layout_says_so_in_both_directions() {
        for layout in witness_layouts() {
            let report = inspect(&layout);
            assert!(
                !report.is_sound(),
                "a witness layout reports sound: {report}"
            );
            assert!(
                !report.faults().is_empty(),
                "a report that is not sound names at least one fault"
            );
            assert_ne!(report.to_string(), "sound");
        }
    }

    #[test]
    fn a_layout_this_crate_would_produce_is_sound() {
        let report = inspect(&sound_layout());
        assert!(report.is_sound(), "{report}");
        assert_eq!(report.to_string(), "sound");

        let overlapping_report = inspect(&layout(
            "日本語",
            vec![line(
                0,
                0..9,
                vec![glyph(0..3, 0, EM), glyph(6..9, 100, EM)],
            )],
        ));
        assert!(
            overlapping_report.is_sound(),
            "overlapping cells: {overlapping_report}"
        );
    }

    /// Compared against the line's composed box, not against [`TextLine::bounds`].
    /// `bounds` unions in the cells of the very glyphs this walks, so a check against it holds for every layout the engine can build and would only ever have failed on a fixture whose `hit_bounds` was left stale — which is what this test used to do.
    #[test]
    fn a_cell_outside_its_line_is_reported() {
        let broken = cell_outside_its_line();
        let report = inspect(&broken);
        assert!(
            kinds(&report).contains(&"cell-escapes-its-line"),
            "{report}"
        );

        let mut sideways = sound_layout();
        sideways.lines[0].glyphs[1].x = 10_i32 * EM;
        assert!(
            !kinds(&inspect(&sideways)).contains(&"cell-escapes-its-line"),
            "{}",
            inspect(&sideways)
        );
    }

    /// `origin` is the cell's inline-start, block-end corner.
    /// Today the two are derived from the same fields, so no layout can break the relationship and it is not a `Fault` — a check with no possible witness is a guess, which `docs/design/invariants.md` rules out.
    /// It is pinned here instead, because a renderer relies on it and a change to `cell_bounds` could end it.
    #[test]
    fn an_origin_is_its_own_cell_corner_in_every_orientation() {
        for mode in WritingMode::ALL {
            for transform in GlyphTransform::ALL {
                let mut placed = glyph(0..3, 3 * EM, 5 * EM);
                placed.writing_mode = mode;
                placed.transform = transform;
                assert_eq!(
                    cell_corner(&placed),
                    (placed.origin().x_26_6(), placed.origin().y_26_6()),
                    "{mode:?} {transform:?}"
                );
            }
        }
    }

    /// An interior cell past the measure is the fault; the last one is hanging punctuation and is exempt, so the witness needs three cells.
    #[test]
    fn an_interior_cell_past_the_measure_is_reported_and_a_hanging_one_is_not() {
        let mut broken = cell_past_the_measure();
        let report = inspect(&broken);
        assert_eq!(
            report
                .faults()
                .iter()
                .filter(|fault| fault.kind() == "cell-escapes-the-measure-silently")
                .count(),
            1,
            "{report}"
        );

        broken.lines[0].inline_extent = inline_value(2 * EM);
        let widened_report = inspect(&broken);
        assert!(
            !kinds(&widened_report).contains(&"cell-escapes-the-measure-silently"),
            "{widened_report}"
        );

        let mut wide = glyph(6..9, EM, EM);
        wide.font_size = block_value(3 * EM);
        wide.advance_x = 3_i32 * EM;
        let mut both_ends = layout(
            "日本語漢字",
            vec![line(
                0,
                0..15,
                vec![
                    glyph(0..3, -EM, EM),
                    glyph(3..6, 0, EM),
                    wide,
                    glyph(9..12, 2 * EM, EM),
                    glyph(12..15, 3 * EM, EM),
                ],
            )],
        );
        both_ends.lines[0].inline_extent = inline_value(3 * EM);
        let both_ends_report = inspect(&both_ends);
        let escaping: Vec<&Fault> = both_ends_report
            .faults()
            .iter()
            .filter(|fault| fault.kind() == "cell-escapes-the-measure-silently")
            .collect();
        assert_eq!(
            escaping,
            [&Fault::CellEscapesTheMeasureSilently {
                line: 0,
                range: 6..9
            }],
            "{both_ends_report}"
        );
    }

    #[test]
    fn lines_sharing_block_coordinates_are_reported() {
        let report = inspect(&lines_at_one_place());
        assert!(kinds(&report).contains(&"lines-overlap"), "{report}");
    }

    #[test]
    fn lines_that_start_late_or_stop_early_are_reported() {
        assert_eq!(
            kinds(&inspect(&lines_that_miss_the_source())),
            ["coverage-starts-late", "coverage-ends-early"]
        );
    }

    #[test]
    fn a_gap_is_a_fault_unless_it_is_the_separator_the_source_holds() {
        let separated = layout(
            "日本\n語",
            vec![
                line(0, 0..6, vec![glyph(0..3, 0, EM), glyph(3..6, EM, EM)]),
                line(1, 7..10, vec![glyph(7..10, 0, 2 * EM)]),
            ],
        );
        let report = inspect(&separated);
        assert!(!kinds(&report).contains(&"lines-do-not-meet"), "{report}");

        let gapped_report = inspect(&lines_with_a_gap());
        assert!(
            kinds(&gapped_report).contains(&"lines-do-not-meet"),
            "{gapped_report}"
        );
    }

    /// Ruby stands beside the body; a cell that shares the body's block range is printed over the text it annotates.
    #[test]
    fn an_annotation_over_its_base_is_reported() {
        let broken = annotation_over_its_base();
        assert!(
            kinds(&inspect(&broken)).contains(&"annotation-overlaps-its-base"),
            "{}",
            inspect(&broken)
        );
    }

    /// Three lines, the third stepping back the way it came.
    #[test]
    fn a_line_that_steps_back_up_the_block_axis_is_reported() {
        let broken = progression_that_reverses();
        assert!(
            kinds(&inspect(&broken)).contains(&"block-progression-reverses"),
            "{}",
            inspect(&broken)
        );
    }

    /// Two cells at one place, attributed to bytes far enough apart that the answer for one cannot also be an answer for the other.
    #[test]
    fn a_cell_the_hit_test_cannot_reach_is_reported() {
        let broken = cell_the_hit_test_cannot_reach();
        assert!(
            kinds(&inspect(&broken)).contains(&"hit-test-misses-its-own-cell"),
            "{}",
            inspect(&broken)
        );
    }

    /// A line edge with no caret is the same failure as a caret nowhere, and used to be skipped in silence.
    #[test]
    fn a_line_edge_with_no_caret_is_reported() {
        let kinds = kinds(&inspect(&line_edge_with_no_caret()));
        assert!(kinds.contains(&"caret-stands-on-no-line"), "{kinds:?}");
    }

    #[test]
    fn every_fault_names_itself_and_says_whether_it_has_a_line() {
        for fault in every_fault() {
            let rendered = fault.to_string();
            assert!(rendered.starts_with(fault.kind()), "{rendered}");
            match fault.line() {
                Some(line) => assert!(rendered.contains(&format!("line {line}")), "{rendered}"),
                None => assert!(!rendered.contains(" on line "), "{rendered}"),
            }
        }
    }

    /// Every kind is produced by a layout, not merely constructible by hand.
    ///
    /// `the_fixture_holds_one_of_every_fault` walks a list of `Fault` values built with struct literals, which is what the rendering tests need and what cannot tell a live statement from dead code.
    /// Four kinds had only that, and one of the four turned out to be a statement no layout could break.
    /// This is the guard: a new `Fault` needs a layout that produces it before it can be added, which is what `docs/design/invariants.md` asks.
    #[test]
    fn every_fault_kind_is_produced_by_some_layout() {
        let mut produced: Vec<&'static str> = witness_layouts()
            .iter()
            .flat_map(|layout| kinds(&inspect(layout)))
            .collect();
        produced.sort_unstable();
        produced.dedup();

        let mut declared: Vec<&'static str> = every_fault().iter().map(Fault::kind).collect();
        declared.sort_unstable();
        declared.dedup();

        assert_eq!(produced, declared, "a fault has no layout that produces it");
    }

    #[test]
    fn a_report_reads_as_a_list_of_places() {
        let mut report = Report::default();
        report.note(Fault::LinesOverlap { line: 2 });
        report.note(Fault::CoverageStartsLate { observed: 3 });
        assert_eq!(
            report.to_string(),
            "2 geometric fault(s):\n  lines-overlap on line 2\n  coverage-starts-late at 3\n"
        );
    }

    #[test]
    fn rectangles_are_compared_in_exact_units() {
        let cell = Rect::from_fixed(0, 0, EM, EM);
        assert!(cell.contains(Point::from_fixed(EM, EM)));
        assert!(!cell.contains(Point::from_fixed(EM + 1, 0)));
        assert_eq!(
            cell.union(Rect::from_fixed(2 * EM, 0, EM, EM)).as_26_6(),
            (0_i32, 0_i32, 3_i32 * EM, EM)
        );
    }

    fn every_fault() -> Vec<Fault> {
        let faults = vec![
            Fault::CellEscapesItsLine {
                line: 1,
                range: 0..3,
            },
            Fault::CellEscapesTheMeasureSilently {
                line: 2,
                range: 6..9,
            },
            Fault::AnnotationOverlapsItsBase {
                line: 2,
                range: 0..6,
            },
            Fault::AnnotationOverlapsAnotherLine {
                line: 1,
                other: 0,
                range: 6..9,
            },
            Fault::LinesOverlap { line: 3 },
            Fault::BlockProgressionReverses {
                line: 4,
                established: 1_i32,
                observed: -1024_i32,
            },
            Fault::CoverageStartsLate { observed: 3 },
            Fault::CoverageEndsEarly {
                observed: 6,
                source: 9,
            },
            Fault::LinesDoNotMeet {
                line: 5,
                previous_end: 6,
                observed_start: 9,
            },
            Fault::CaretStandsOnNoLine {
                offset: 4,
                upstream: true,
            },
            Fault::HitTestMissesItsOwnCell {
                line: 6,
                range: 0..3,
                answered: 9,
            },
        ];
        let mut seen = [false; 11];
        for fault in &faults {
            let index = match fault {
                Fault::CellEscapesItsLine { .. } => 0,
                Fault::CellEscapesTheMeasureSilently { .. } => 1,
                Fault::AnnotationOverlapsItsBase { .. } => 2,
                Fault::AnnotationOverlapsAnotherLine { .. } => 3,
                Fault::LinesOverlap { .. } => 4,
                Fault::BlockProgressionReverses { .. } => 5,
                Fault::CoverageStartsLate { .. } => 6,
                Fault::CoverageEndsEarly { .. } => 7,
                Fault::LinesDoNotMeet { .. } => 8,
                Fault::CaretStandsOnNoLine { .. } => 9,
                Fault::HitTestMissesItsOwnCell { .. } => 10,
            };
            assert!(!seen[index], "duplicate fault fixture");
            seen[index] = true;
        }
        assert!(seen.into_iter().all(core::convert::identity));
        faults
    }

    /// The geometry predicates, at the exact edges they decide.
    ///
    /// They are private helpers reached through `inspect`, and a corpus only exercises the answers its own fixtures happen to need: every one of them survived a mutation that moved a `<` to a `<=`, turned an `&&` into an `||`, or deleted the vertical arm outright.
    /// A predicate is cheapest to state directly, so here it is stated directly.
    mod predicates {
        use crate::WritingMode;
        use crate::result::{Point, Rect, TextLine};
        use crate::verify::{
            block_origin, caret_position, contains, inline_size, inline_start, within_block,
            within_inline,
        };

        const EM: i32 = 1024;

        /// A horizontal line: one em down the block axis, four along the inline.
        fn horizontal() -> Rect {
            Rect::from_fixed(0, 0, 4 * EM, EM)
        }

        /// The same line turned: the block axis is x and runs one em.
        fn vertical() -> Rect {
            Rect::from_fixed(0, 0, EM, 4 * EM)
        }

        fn outer(mode: WritingMode) -> Rect {
            match mode {
                WritingMode::VerticalRl => vertical(),
                WritingMode::HorizontalTb => horizontal(),
            }
        }

        #[test]
        fn a_cell_flush_with_an_edge_is_inside_and_one_unit_past_it_is_not() {
            for mode in WritingMode::ALL {
                let box_of = outer(mode);

                let (flush_block, flush_inline) = match mode {
                    WritingMode::VerticalRl => (
                        Rect::from_fixed(0, 0, EM, EM),
                        Rect::from_fixed(0, 3 * EM, EM, EM),
                    ),
                    WritingMode::HorizontalTb => (
                        Rect::from_fixed(0, 0, EM, EM),
                        Rect::from_fixed(3 * EM, 0, EM, EM),
                    ),
                };
                assert!(within_block(mode, box_of, flush_block), "{mode:?}");
                assert!(within_inline(mode, box_of, flush_inline), "{mode:?}");

                let (block_low, block_high, inline_low, inline_high) = match mode {
                    WritingMode::VerticalRl => (
                        Rect::from_fixed(-1, 0, EM, EM),
                        Rect::from_fixed(1, 0, EM, EM),
                        Rect::from_fixed(0, -1, EM, EM),
                        Rect::from_fixed(0, 3 * EM + 1, EM, EM),
                    ),
                    WritingMode::HorizontalTb => (
                        Rect::from_fixed(0, -1, EM, EM),
                        Rect::from_fixed(0, 1, EM, EM),
                        Rect::from_fixed(-1, 0, EM, EM),
                        Rect::from_fixed(3 * EM + 1, 0, EM, EM),
                    ),
                };
                assert!(!within_block(mode, box_of, block_low), "{mode:?}");
                assert!(!within_block(mode, box_of, block_high), "{mode:?}");
                assert!(!within_inline(mode, box_of, inline_low), "{mode:?}");
                assert!(!within_inline(mode, box_of, inline_high), "{mode:?}");
            }

            assert!(contains(horizontal(), Rect::from_fixed(0, 0, 4 * EM, EM)));
            for escaping in [
                Rect::from_fixed(-1, 0, EM, EM),
                Rect::from_fixed(0, -1, EM, EM),
                Rect::from_fixed(4 * EM, 0, EM, EM),
                Rect::from_fixed(0, 1, EM, EM),
            ] {
                assert!(!contains(horizontal(), escaping), "{escaping:?}");
            }
        }

        #[test]
        fn each_axis_is_named_after_the_text_and_not_the_screen() {
            let cell = Rect::from_fixed(7, 11, EM, 2 * EM);
            assert_eq!(inline_start(WritingMode::HorizontalTb, cell), 7_i32);
            assert_eq!(inline_start(WritingMode::VerticalRl, cell), 11_i32);
            assert_eq!(inline_size(WritingMode::HorizontalTb, cell), EM);
            assert_eq!(inline_size(WritingMode::VerticalRl, cell), 2_i32 * EM);

            let line = TextLine {
                trims: Vec::new(),
                range: 0..0,
                origin: Point::from_fixed(7, 11),
                inline_extent: jlreq_core::InlineExtent::zero(),
                block_extent: jlreq_core::BlockExtent::zero(),
                writing_mode: WritingMode::HorizontalTb,
                glyphs: Vec::new(),
                glyphless_cells: Vec::new(),
                hit_bounds: None,
                index: 0,
                paragraph_index: 0,
                first_in_paragraph: true,
                last_in_paragraph: true,
            };
            assert_eq!(block_origin(&line, WritingMode::HorizontalTb), 11_i32);
            assert_eq!(block_origin(&line, WritingMode::VerticalRl), 7_i32);
        }

        /// A caret is one unit thick so that it can be filled; the position it marks is the caret without that unit, on whichever axis carries it.
        #[test]
        fn a_caret_position_is_the_caret_without_its_thickness() {
            let horizontal =
                caret_position(Rect::from_fixed(3, 5, 1, EM), WritingMode::HorizontalTb);
            assert_eq!(horizontal.as_26_6(), (3_i32, 5_i32, 0_i32, EM));
            let vertical = caret_position(Rect::from_fixed(3, 5, EM, 1), WritingMode::VerticalRl);
            assert_eq!(vertical.as_26_6(), (3_i32, 5_i32, EM, 0_i32));
        }
    }

    /// A line is excused from the measure by an overfull diagnostic whose range **overlaps** it, and the ranges are half-open.
    ///
    /// The overlap test survived every mutation of both its comparisons and of the conjunction between them, because no fixture puts a diagnostic's range flush against a line's edge — the one place the answer changes.
    #[test]
    fn an_overfull_range_excuses_the_lines_it_overlaps_and_no_others() {
        let mut broken = cell_past_the_measure();
        broken.lines[0].range = 3..6;
        broken.source = "日本語".to_owned();

        for (range, excused) in [
            (0..3, false),
            (6..9, false),
            (0..4, true),
            (5..9, true),
            (3..6, true),
        ] {
            let mut layout = broken.clone();
            layout.diagnostics = vec![crate::result::Diagnostic {
                code: "layout.overfull",
                severity: crate::DiagnosticSeverity::Warning,
                range: Some(range.clone()),
                message: "the line holds more than its measure",
                jlreq: Some("3.8.1"),
            }];
            let reported = kinds(&inspect(&layout)).contains(&"cell-escapes-the-measure-silently");
            assert_eq!(reported, !excused, "{range:?}");
        }
    }
}
