// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! One decision per line, in a shape a person reads and a diff aligns.
//!
//! Every quantity here is already an integer or a closed enum, so the rendering needs no allocation, no `std`, and no `Debug` — `Debug` output is not a stable format and a golden file written against it would be pinned to the compiler rather than to this crate.
//! The field order is fixed per variant for the same reason.

use core::fmt;

use super::{Event, Fact, SearchCost, Site, Trace};
use crate::layout::CoordinateTransform;
use crate::model::WritingMode;
use crate::paragraph::Alignment;

/// An optional ordinal, rendered as the absence rather than omitted.
///
/// A field that disappears when it is empty makes two events with different facts render identically, which is the one thing a golden diff must never do.
struct Optional<T>(Option<T>);

impl<T: fmt::Display> fmt::Display for Optional<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some(ref value) => write!(formatter, "{value}"),
            None => formatter.write_str("-"),
        }
    }
}

/// A search cost, rendered as the pair the search compares: the overrun, then the rest.
struct Pair(SearchCost);

impl fmt::Display for Pair {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "({},{})", self.0.overrun, self.0.rest)
    }
}

/// Which of §3.3's three positionings a reading is set under.
const fn ruby_kind(kind: crate::construct::RubyKind) -> &'static str {
    match kind {
        crate::construct::RubyKind::Mono => "mono",
        crate::construct::RubyKind::Group => "group",
        crate::construct::RubyKind::Jukugo => "jukugo",
    }
}

/// The width the kind column is padded to, so sites and fields line up in a diff.
const KIND_WIDTH: usize = 24;

/// The identifier a reader can use to tell one rendering generation from another.
const FORMAT: &str = "jlreq.trace/1";

impl fmt::Display for Site {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(formatter, "L{line:02} ")?,
            None => write!(formatter, "P   ")?,
        }
        if self.clusters.start.saturating_add(1) == self.clusters.end {
            write!(formatter, "c{}", self.clusters.start)?;
        } else {
            write!(formatter, "c{}..{}", self.clusters.start, self.clusters.end)?;
        }
        write!(formatter, " b{}..{}", self.bytes.start, self.bytes.end)
    }
}

impl fmt::Display for Event {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = self.fact.kind();
        write!(formatter, "{kind:KIND_WIDTH$} {site} ", site = self.site)?;
        write_fields(&self.fact, formatter)?;
        if let Some(address) = self.fact.jlreq() {
            write!(formatter, " {address}")?;
        }
        Ok(())
    }
}

impl fmt::Display for Trace {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            formatter,
            "{FORMAT} events={count} categories=0x{bits:04x} truncated={truncated}",
            count = self.events().len(),
            bits = self.categories().bits(),
            truncated = flag(self.is_truncated()),
        )?;
        for (ordinal, event) in self.events().iter().enumerate() {
            writeln!(formatter, "{ordinal:04} {event}")?;
        }
        Ok(())
    }
}

/// A boolean as one column, because `true` and `false` do not align.
const fn flag(value: bool) -> u8 {
    if value { 1 } else { 0 }
}

/// The writing mode as a stable token.
const fn writing_mode(mode: WritingMode) -> &'static str {
    match mode {
        WritingMode::HorizontalTb => "horizontal-tb",
        WritingMode::VerticalRl => "vertical-rl",
    }
}

/// The local transform as a stable token.
const fn coordinate_transform(transform: CoordinateTransform) -> &'static str {
    match transform {
        CoordinateTransform::Identity => "identity",
        CoordinateTransform::RotateClockwise => "rotate-clockwise",
        CoordinateTransform::TateChuYoko => "tate-chu-yoko",
    }
}

/// The alignment as a stable token.
const fn alignment(value: Alignment) -> &'static str {
    match value {
        Alignment::Start => "start",
        Alignment::Center => "center",
        Alignment::End => "end",
        Alignment::Justify => "justify",
    }
}

/// The fields of one decision, in the order this variant fixes.
///
/// There is no wildcard arm: a new [`Fact`] does not compile until it is rendered.
fn write_fields(fact: &Fact, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    match fact {
        Fact::ParagraphPrepared { .. } | Fact::SearchCandidate { .. } => {
            write_prepare_search(fact, formatter)
        },
        Fact::SearchCandidateRefused { .. }
        | Fact::SearchBoundStop { .. }
        | Fact::SearchRefused { .. }
        | Fact::LineChosen { .. } => write_search_decision(fact, formatter),
        Fact::LineFit { .. } | Fact::BoundarySpace { .. } => write_line_fit(fact, formatter),
        Fact::ReductionSite { .. } | Fact::ReductionStage { .. } | Fact::Hanging { .. } => {
            write_reduction(fact, formatter)
        },
        Fact::ExpansionSite { .. }
        | Fact::ExpansionStage { .. }
        | Fact::ExpansionResidual { .. } => write_expansion(fact, formatter),
        Fact::Warichu { .. } | Fact::Furiwake { .. } | Fact::TateChuYoko { .. } => {
            write_multiline(fact, formatter)
        },
        Fact::ClusterPlaced { .. } | Fact::LineFinished { .. } => write_placement(fact, formatter),
        Fact::ClusterClassified { .. }
        | Fact::FrameTrimmed { .. }
        | Fact::TabResolved { .. }
        | Fact::WidowPass { .. } => write_input(fact, formatter),
        Fact::RubyPlanned { .. } | Fact::RubyOverhang { .. } => write_ruby(fact, formatter),
        Fact::Emphasis { .. }
        | Fact::ReferenceMark { .. }
        | Fact::Script { .. }
        | Fact::Jidori { .. } => write_inline(fact, formatter),
    }
}

fn write_prepare_search(fact: &Fact, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    if let Fact::ParagraphPrepared {
        clusters,
        candidates,
        constructs,
        fast_measure,
        line_extent,
        writing_mode: mode,
        alignment: align,
    } = *fact
    {
        return write!(
            formatter,
            "clusters={clusters} candidates={candidates} constructs={constructs} \
             fast={fast} extent={line_extent} mode={mode} align={align}",
            fast = flag(fast_measure),
            mode = writing_mode(mode),
            align = alignment(align),
        );
    }
    if let Fact::SearchCandidate {
        start_candidate,
        end_candidate,
        natural_width,
        reduced_width,
        available,
        delta,
        shortfall,
        badness,
        discretionary,
        warichu,
        formula,
        widow,
        edge_cost,
        total_cost,
        is_last,
        accepted,
    } = *fact
    {
        return write!(
            formatter,
            "start={start_candidate} end={end_candidate} natural={natural_width} \
             reduced={reduced_width} avail={available} delta={delta} shortfall={shortfall} \
             badness={badness} disc={discretionary} warichu={warichu} formula={formula} \
             widow={widow} edge={edge} total={total} last={last} accepted={accepted}",
            edge = Pair(edge_cost),
            total = Pair(total_cost),
            last = flag(is_last),
            accepted = flag(accepted),
        );
    }
    Err(fmt::Error)
}

fn write_search_decision(fact: &Fact, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    if let Fact::SearchCandidateRefused { candidate } = *fact {
        return write!(formatter, "candidate={candidate}");
    }
    if let Fact::SearchBoundStop {
        start_candidate,
        end_candidate,
        minimum_width,
        available,
        best_cost,
    } = *fact
    {
        return write!(
            formatter,
            "start={start_candidate} end={end_candidate} minimum={minimum_width} \
             avail={available} best={best}",
            best = Pair(best_cost),
        );
    }
    if let Fact::SearchRefused { charged, limit } = *fact {
        return write!(formatter, "charged={charged} limit={limit}");
    }
    if let Fact::LineChosen {
        line,
        start_candidate,
        end_candidate,
        edge_cost,
    } = *fact
    {
        return write!(
            formatter,
            "line={line} start={start_candidate} end={end_candidate} edge={edge}",
            edge = Pair(edge_cost),
        );
    }
    Err(fmt::Error)
}

fn write_line_fit(fact: &Fact, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    if let Fact::LineFit {
        is_last,
        content_width,
        available,
        remaining,
        cluster_count,
        justify,
        need,
        alignment_offset,
    } = *fact
    {
        return write!(
            formatter,
            "last={last} content={content_width} avail={available} remaining={remaining} \
             clusters={cluster_count} justify={justify} need={need} offset={alignment_offset}",
            last = flag(is_last),
            justify = flag(justify),
        );
    }
    if let Fact::BoundarySpace {
        before_class,
        after_class,
        before_size,
        after_size,
        before_solid,
        after_solid,
        before_term,
        after_term,
        applied,
    } = *fact
    {
        return write!(
            formatter,
            "before={before_class:02} after={after_class:02} bsize={before_size} \
             asize={after_size} bsolid={bsolid} asolid={asolid} terms={before_term},{after_term} \
             applied={applied}",
            bsolid = flag(before_solid),
            asolid = flag(after_solid),
        );
    }
    Err(fmt::Error)
}

fn write_reduction(fact: &Fact, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    if let Fact::ReductionSite {
        boundary,
        weight,
        capacity,
        stage,
        discrete,
    } = *fact
    {
        return write!(
            formatter,
            "boundary={boundary} weight={weight} capacity={capacity} stage={stage} \
             discrete={discrete}",
            discrete = flag(discrete),
        );
    }
    if let Fact::ReductionStage {
        stage,
        need,
        discrete_taken,
        capacity,
        taken,
        remaining,
    } = *fact
    {
        return write!(
            formatter,
            "stage={stage} need={need} discrete={discrete_taken} capacity={capacity} \
             taken={taken} remaining={remaining}"
        );
    }
    if let Fact::Hanging {
        occupied,
        available,
        amount,
    } = *fact
    {
        return write!(
            formatter,
            "occupied={occupied} avail={available} amount={amount}"
        );
    }
    Err(fmt::Error)
}

fn write_expansion(fact: &Fact, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    if let Fact::ExpansionSite {
        boundary,
        weight,
        cap,
        stage,
        residual,
    } = *fact
    {
        return {
            write!(formatter, "boundary={boundary} weight={weight}")?;
            if let Some(cap) = cap {
                write!(formatter, " cap={cap}")?;
            }
            if let Some(stage) = stage {
                write!(formatter, " stage={stage}")?;
            }
            write!(formatter, " residual={residual}", residual = flag(residual))
        };
    }
    if let Fact::ExpansionStage {
        stage,
        sites,
        capacity,
        taken,
        remaining,
    } = *fact
    {
        return write!(
            formatter,
            "stage={stage} sites={sites} capacity={capacity} taken={taken} remaining={remaining}"
        );
    }
    if let Fact::ExpansionResidual { sites, amount } = *fact {
        return write!(formatter, "sites={sites} amount={amount}");
    }
    Err(fmt::Error)
}

fn write_multiline(fact: &Fact, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    if let Fact::Warichu {
        first_width,
        second_width,
        advance,
    } = *fact
    {
        return write!(
            formatter,
            "first={first_width} second={second_width} advance={advance}"
        );
    }
    if let Fact::Furiwake {
        columns,
        lanes,
        line_gap,
        advance,
        block_extent,
    } = *fact
    {
        return write!(
            formatter,
            "columns={columns} lanes={lanes} gap={line_gap} advance={advance} \
             block_extent={block_extent}"
        );
    }
    if let Fact::TateChuYoko {
        members,
        horizontal_width,
        block_extent,
    } = *fact
    {
        return write!(
            formatter,
            "members={members} horizontal={horizontal_width} block_extent={block_extent}"
        );
    }
    Err(fmt::Error)
}

fn write_placement(fact: &Fact, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    if let Fact::ClusterPlaced {
        ordinal,
        inline,
        block,
        advance,
        transform,
    } = *fact
    {
        return write!(
            formatter,
            "ordinal={ordinal} inline={inline} block={block} advance={advance} \
             transform={transform}",
            transform = coordinate_transform(transform),
        );
    }
    if let Fact::LineFinished {
        inline_origin,
        block_origin,
        inline_extent,
        block_extent,
        clusters,
        attachments,
    } = *fact
    {
        return write!(
            formatter,
            "inline={inline_origin} block={block_origin} extent={inline_extent} \
             block_extent={block_extent} clusters={clusters} attachments={attachments}"
        );
    }
    Err(fmt::Error)
}

fn write_input(fact: &Fact, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    if let Fact::ClusterClassified {
        ordinal,
        class,
        listed,
        construct,
    } = *fact
    {
        return write!(
            formatter,
            "c{ordinal} class={class} listed={listed} construct={construct}",
            listed = Optional(listed),
            construct = Optional(construct)
        );
    }
    if let Fact::FrameTrimmed {
        ordinal,
        supplied,
        intrinsic,
        before,
        after,
    } = *fact
    {
        return write!(
            formatter,
            "c{ordinal} supplied={supplied} intrinsic={intrinsic} before={before} after={after}"
        );
    }
    if let Fact::TabResolved {
        ordinal,
        stop,
        from,
        to,
        advance,
    } = *fact
    {
        return write!(
            formatter,
            "c{ordinal} stop={stop} from={from} to={to} advance={advance}",
            stop = Optional(stop)
        );
    }
    if let Fact::WidowPass {
        minimum,
        natural_clusters,
        natural_lines,
        bought_clusters,
        bought_lines,
        bought,
    } = *fact
    {
        return write!(
            formatter,
            "minimum={minimum} natural={natural_clusters}/{natural_lines} \
             bought={bought_clusters}/{bought_lines} taken={bought}",
            bought = flag(bought)
        );
    }
    Err(fmt::Error)
}

fn write_ruby(fact: &Fact, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    if let Fact::RubyPlanned {
        construct,
        kind,
        base_clusters,
        annotation_clusters,
        base_width,
        annotation_width,
        surplus,
    } = *fact
    {
        return write!(
            formatter,
            "construct={construct} kind={kind} base={base_clusters} reading=\
             {annotation_clusters} base_width={base_width} reading_width={annotation_width} \
             surplus={surplus}",
            kind = ruby_kind(kind)
        );
    }
    if let Fact::RubyOverhang {
        construct,
        before_allowance,
        after_allowance,
        before_taken,
        after_taken,
    } = *fact
    {
        return write!(
            formatter,
            "construct={construct} allow={before_allowance},{after_allowance} \
             taken={before_taken},{after_taken}"
        );
    }
    Err(fmt::Error)
}

fn write_inline(fact: &Fact, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    if let Fact::Emphasis {
        construct,
        marks,
        size,
    } = *fact
    {
        return write!(formatter, "construct={construct} marks={marks} size={size}");
    }
    if let Fact::ReferenceMark {
        construct,
        advance,
        size,
    } = *fact
    {
        return write!(
            formatter,
            "construct={construct} advance={advance} size={size}"
        );
    }
    if let Fact::Script {
        construct,
        mirrored,
        advance,
        size,
    } = *fact
    {
        return write!(
            formatter,
            "construct={construct} mirrored={mirrored} advance={advance} size={size}",
            mirrored = flag(mirrored)
        );
    }
    if let Fact::Jidori {
        construct,
        cells,
        natural,
        target,
        surplus,
        sites,
    } = *fact
    {
        return write!(
            formatter,
            "construct={construct} cells={cells} natural={natural} target={target} \
             surplus={surplus} sites={sites}"
        );
    }
    Err(fmt::Error)
}

#[cfg(test)]
mod tests {
    use alloc::format;
    use alloc::string::String;
    use alloc::vec::Vec;

    use super::{FORMAT, KIND_WIDTH};
    use crate::generated::rule_address;
    use crate::layout::CoordinateTransform;
    use crate::model::WritingMode;
    use crate::paragraph::Alignment;
    use crate::trace::{Categories, Fact, SearchCost, Site, Trace};

    /// A search cost from its two components, so a fixture states one on one line.
    const fn pair(overrun: u64, rest: u64) -> SearchCost {
        SearchCost { overrun, rest }
    }

    /// One instance of every variant beside the exact line it must render as.
    ///
    /// The field values are deliberately distinct and non-round, so a swapped field, a dropped separator, or an off-by-one in the padding changes the expected string.
    fn every_rendering() -> Vec<(Site, Fact, &'static str)> {
        let mut all = every_composition_rendering();
        all.extend(every_explanatory_rendering());
        all
    }

    fn every_composition_rendering() -> Vec<(Site, Fact, &'static str)> {
        let mut all = Vec::new();
        all.extend(prepare_search_renderings());
        all.extend(search_decision_renderings());
        all.extend(line_fit_renderings());
        all.extend(reduction_renderings());
        all.extend(expansion_renderings());
        all.extend(multiline_renderings());
        all.extend(placement_renderings());
        all
    }

    fn prepare_search_renderings() -> Vec<(Site, Fact, &'static str)> {
        alloc::vec![
            (
                Site::paragraph(0..7, 0..21),
                Fact::ParagraphPrepared {
                    clusters: 7,
                    candidates: 5,
                    constructs: 3,
                    fast_measure: true,
                    line_extent: crate::InlineExtent::from_units(4_001),
                    writing_mode: WritingMode::VerticalRl,
                    alignment: Alignment::Center,
                },
                "prepare.paragraph        P    c0..7 b0..21 clusters=7 candidates=5 \
                 constructs=3 fast=1 extent=4001 mode=vertical-rl align=center",
            ),
            (
                Site::paragraph(2..9, 6..27),
                Fact::SearchCandidate {
                    start_candidate: 2,
                    end_candidate: 9,
                    natural_width: 4_103,
                    reduced_width: 3_907,
                    available: 4_001,
                    delta: 94,
                    shortfall: 11,
                    badness: 13,
                    discretionary: 5_184_000,
                    warichu: 17,
                    formula: 19,
                    widow: 23,
                    edge_cost: pair(0, 5_184_072),
                    total_cost: pair(7, 5_184_089),
                    is_last: false,
                    accepted: true,
                },
                "search.candidate         P    c2..9 b6..27 start=2 end=9 natural=4103 \
                 reduced=3907 avail=4001 delta=94 shortfall=11 badness=13 disc=5184000 \
                 warichu=17 formula=19 widow=23 edge=(0,5184072) total=(7,5184089) last=0 \
                 accepted=1 3.8.1",
            ),
        ]
    }

    fn search_decision_renderings() -> Vec<(Site, Fact, &'static str)> {
        alloc::vec![
            (
                Site::paragraph(4..4, 12..12),
                Fact::SearchCandidateRefused { candidate: 4 },
                "search.refused-candidate P    c4..4 b12..12 candidate=4 C",
            ),
            (
                Site::paragraph(1..6, 3..18),
                Fact::SearchBoundStop {
                    start_candidate: 1,
                    end_candidate: 6,
                    minimum_width: 4_201,
                    available: 4_001,
                    best_cost: pair(3, 29),
                },
                "search.bound-stop        P    c1..6 b3..18 start=1 end=6 minimum=4201 \
                 avail=4001 best=(3,29) 3.8.1",
            ),
            (
                Site::paragraph(0..7, 0..21),
                Fact::SearchRefused {
                    charged: 67,
                    limit: 67,
                },
                "search.refused           P    c0..7 b0..21 charged=67 limit=67",
            ),
            (
                Site::on_line(3, 5..6, 15..18),
                Fact::LineChosen {
                    line: 3,
                    start_candidate: 2,
                    end_candidate: 5,
                    edge_cost: pair(0, 31),
                },
                "search.chosen            L03  c5 b15..18 line=3 start=2 end=5 edge=(0,31)",
            ),
        ]
    }

    fn line_fit_renderings() -> Vec<(Site, Fact, &'static str)> {
        alloc::vec![
            (
                Site::on_line(1, 0..5, 0..15),
                Fact::LineFit {
                    is_last: false,
                    content_width: 4_307,
                    available: 4_001,
                    remaining: -306,
                    cluster_count: 5,
                    justify: false,
                    need: -306,
                    alignment_offset: 37,
                },
                "line.fit                 L01  c0..5 b0..15 last=0 content=4307 avail=4001 \
                 remaining=-306 clusters=5 justify=0 need=-306 offset=37 3.8.1",
            ),
            (
                Site::on_line(1, 1..2, 3..6),
                Fact::BoundarySpace {
                    before_class: 1,
                    after_class: 27,
                    before_size: 1_009,
                    after_size: 1_013,
                    before_solid: false,
                    after_solid: true,
                    before_term: 0,
                    after_term: 253,
                    applied: 253,
                },
                "space.boundary           L01  c1 b3..6 before=01 after=27 bsize=1009 \
                 asize=1013 bsolid=0 asolid=1 terms=0,253 applied=253 B.1@cl-01,cl-27",
            ),
        ]
    }

    fn reduction_renderings() -> Vec<(Site, Fact, &'static str)> {
        alloc::vec![
            (
                Site::on_line(1, 2..3, 6..9),
                Fact::ReductionSite {
                    boundary: 2,
                    weight: 1_009,
                    capacity: 251,
                    stage: 3,
                    discrete: true,
                },
                "reduce.site              L01  c2 b6..9 boundary=2 weight=1009 capacity=251 \
                 stage=3 discrete=1 3.8.3",
            ),
            (
                Site::on_line(1, 0..5, 0..15),
                Fact::ReductionStage {
                    stage: 4,
                    need: 306,
                    discrete_taken: 41,
                    capacity: 199,
                    taken: 173,
                    remaining: 92,
                },
                "reduce.stage             L01  c0..5 b0..15 stage=4 need=306 discrete=41 \
                 capacity=199 taken=173 remaining=92 3.8.3",
            ),
        ]
    }

    fn expansion_renderings() -> Vec<(Site, Fact, &'static str)> {
        alloc::vec![
            (
                Site::on_line(2, 3..4, 9..12),
                Fact::ExpansionSite {
                    boundary: 3,
                    weight: 1_013,
                    cap: Some(257),
                    stage: Some(2),
                    residual: false,
                },
                "expand.site              L02  c3 b9..12 boundary=3 weight=1013 cap=257 stage=2 \
                 residual=0 3.8.4",
            ),
            (
                Site::on_line(2, 4..5, 12..15),
                Fact::ExpansionSite {
                    boundary: 4,
                    weight: 1_019,
                    cap: None,
                    stage: None,
                    residual: true,
                },
                "expand.site              L02  c4 b12..15 boundary=4 weight=1019 residual=1 3.8.4",
            ),
            (
                Site::on_line(2, 0..6, 0..18),
                Fact::ExpansionStage {
                    stage: 3,
                    sites: 2,
                    capacity: 514,
                    taken: 263,
                    remaining: 269,
                },
                "expand.stage             L02  c0..6 b0..18 stage=3 sites=2 capacity=514 \
                 taken=263 remaining=269 3.8.4",
            ),
            (
                Site::on_line(2, 0..6, 0..18),
                Fact::ExpansionResidual {
                    sites: 3,
                    amount: 269,
                },
                "expand.residual          L02  c0..6 b0..18 sites=3 amount=269 3.8.4",
            ),
        ]
    }

    fn multiline_renderings() -> Vec<(Site, Fact, &'static str)> {
        alloc::vec![
            (
                Site::on_line(4, 0..7, 0..21),
                Fact::Hanging {
                    occupied: 4_271,
                    available: 4_001,
                    amount: 271,
                },
                "hang.line-end            L04  c0..7 b0..21 occupied=4271 avail=4001 amount=271 \
                 2.5.1",
            ),
            (
                Site::on_line(3, 1..4, 3..12),
                Fact::Warichu {
                    first_width: crate::InlineExtent::from_units(1_511),
                    second_width: crate::InlineExtent::from_units(1_523),
                    advance: crate::InlineExtent::from_units(1_531),
                },
                "warichu.block            L03  c1..4 b3..12 first=1511 second=1523 advance=1531 \
                 3.4.1",
            ),
            (
                Site::on_line(3, 4..9, 12..27),
                Fact::Furiwake {
                    columns: 3,
                    lanes: 2,
                    line_gap: crate::BlockExtent::from_units(101),
                    advance: crate::InlineExtent::from_units(2_003),
                    block_extent: crate::BlockExtent::from_units(3_209),
                },
                "furiwake.block           L03  c4..9 b12..27 columns=3 lanes=2 gap=101 \
                 advance=2003 block_extent=3209 3.7.2",
            ),
        ]
    }

    fn placement_renderings() -> Vec<(Site, Fact, &'static str)> {
        alloc::vec![
            (
                Site::on_line(4, 2..4, 6..12),
                Fact::TateChuYoko {
                    members: 2,
                    horizontal_width: crate::ExactBlockExtent::from_units(1_409),
                    block_extent: crate::BlockExtent::from_units(1_409),
                },
                "tcy.group                L04  c2..4 b6..12 members=2 horizontal=1409 \
                 block_extent=1409 3.2.5",
            ),
            (
                Site::on_line(4, 0..9, 21..24),
                Fact::ClusterPlaced {
                    ordinal: 7,
                    inline: crate::InlineOffset::from_units(4_007),
                    block: crate::BlockOffset::from_units(-1_013),
                    advance: crate::InlineExtent::from_units(1_019),
                    transform: CoordinateTransform::RotateClockwise,
                },
                "place.cluster            L04  c0..9 b21..24 ordinal=7 inline=4007 block=-1013 \
                 advance=1019 transform=rotate-clockwise",
            ),
            (
                Site::on_line(5, 0..8, 0..24),
                Fact::LineFinished {
                    inline_origin: crate::InlineOffset::from_units(37),
                    block_origin: crate::BlockOffset::from_units(1_009),
                    inline_extent: crate::InlineExtent::from_units(3_989),
                    block_extent: crate::BlockExtent::from_units(1_013),
                    clusters: 8,
                    attachments: 2,
                },
                "line.finished            L05  c0..8 b0..24 inline=37 block=1009 extent=3989 \
                 block_extent=1013 clusters=8 attachments=2 3.8.1",
            ),
        ]
    }

    /// The explanatory families' renderings.
    fn every_explanatory_rendering() -> Vec<(Site, Fact, &'static str)> {
        let mut all = Vec::new();
        all.extend(input_renderings());
        all.extend(ruby_renderings());
        all.extend(flow_renderings());
        all.extend(inline_renderings());
        all
    }

    fn input_renderings() -> Vec<(Site, Fact, &'static str)> {
        alloc::vec![
            (
                Site::paragraph(2..3, 6..9),
                Fact::ClusterClassified {
                    ordinal: 2,
                    class: 22,
                    listed: Some(19),
                    construct: Some(0),
                },
                "classify.cluster         P    c2 b6..9 c2 class=22 listed=19 construct=0 3.9.2",
            ),
            (
                Site::paragraph(3..4, 9..12),
                Fact::ClusterClassified {
                    ordinal: 3,
                    class: 7,
                    listed: None,
                    construct: None,
                },
                "classify.cluster         P    c3 b9..12 c3 class=7 listed=- construct=- 3.9.2",
            ),
            (
                Site::on_line(0, 3..4, 9..12),
                Fact::FrameTrimmed {
                    ordinal: 3,
                    supplied: 1_000,
                    intrinsic: 500,
                    before: 0,
                    after: 500,
                },
                "trim.frame               L00 c3 b9..12 c3 supplied=1000 intrinsic=500 \
                 before=0 after=500 3.1.2",
            ),
        ]
    }

    fn ruby_renderings() -> Vec<(Site, Fact, &'static str)> {
        alloc::vec![
            (
                Site::on_line(0, 0..2, 0..6),
                Fact::RubyPlanned {
                    construct: 0,
                    kind: crate::construct::RubyKind::Mono,
                    base_clusters: 2,
                    annotation_clusters: 4,
                    base_width: 2_000,
                    annotation_width: 2_000,
                    surplus: 0,
                },
                "ruby.plan                L00 c0..2 b0..6 construct=0 kind=mono base=2 \
                 reading=4 base_width=2000 reading_width=2000 surplus=0 3.3.5",
            ),
            (
                Site::on_line(0, 0..2, 0..6),
                Fact::RubyOverhang {
                    construct: 0,
                    before_allowance: 500,
                    after_allowance: 250,
                    before_taken: 250,
                    after_taken: 250,
                },
                "ruby.overhang            L00 c0..2 b0..6 construct=0 allow=500,250 \
                 taken=250,250 3.3.8",
            ),
        ]
    }

    fn flow_renderings() -> Vec<(Site, Fact, &'static str)> {
        alloc::vec![
            (
                Site::on_line(0, 4..5, 12..13),
                Fact::TabResolved {
                    ordinal: 4,
                    stop: Some(1),
                    from: 1_000,
                    to: 4_000,
                    advance: crate::InlineExtent::from_units(3_000),
                },
                "tab.stop                 L00 c4 b12..13 c4 stop=1 from=1000 to=4000 \
                 advance=3000 3.6.2",
            ),
            (
                Site::on_line(1, 9..10, 27..28),
                Fact::TabResolved {
                    ordinal: 9,
                    stop: None,
                    from: 9_000,
                    to: 10_000,
                    advance: crate::InlineExtent::from_units(1_000),
                },
                "tab.stop                 L01 c9 b27..28 c9 stop=- from=9000 to=10000 \
                 advance=1000 3.6.2",
            ),
            (
                Site::paragraph(0..12, 0..36),
                Fact::WidowPass {
                    minimum: 2,
                    natural_clusters: 1,
                    natural_lines: 3,
                    bought_clusters: 2,
                    bought_lines: 3,
                    bought: true,
                },
                "widow.pass               P    c0..12 b0..36 minimum=2 natural=1/3 \
                 bought=2/3 taken=1 3.5.4",
            ),
        ]
    }

    fn inline_renderings() -> Vec<(Site, Fact, &'static str)> {
        alloc::vec![
            (
                Site::on_line(0, 0..3, 0..9),
                Fact::Emphasis {
                    construct: 1,
                    marks: 3,
                    size: crate::InlineExtent::from_units(500),
                },
                "ornament.emphasis        L00 c0..3 b0..9 construct=1 marks=3 size=500 3.3.9",
            ),
            (
                Site::on_line(0, 0..3, 0..9),
                Fact::ReferenceMark {
                    construct: 2,
                    advance: crate::InlineExtent::from_units(500),
                    size: crate::InlineExtent::from_units(500),
                },
                "ornament.reference-mark  L00 c0..3 b0..9 construct=2 advance=500 size=500 \
                 4.2.3",
            ),
            (
                Site::on_line(0, 0..3, 0..9),
                Fact::Script {
                    construct: 3,
                    mirrored: true,
                    advance: crate::InlineExtent::from_units(500),
                    size: crate::InlineExtent::from_units(500),
                },
                "ornament.script          L00 c0..3 b0..9 construct=3 mirrored=1 advance=500 \
                 size=500 3.7.1",
            ),
            (
                Site::on_line(0, 0..3, 0..9),
                Fact::Jidori {
                    construct: 4,
                    cells: 5,
                    natural: 3_000,
                    target: 5_000,
                    surplus: 2_000,
                    sites: 2,
                },
                "jidori.run               L00 c0..3 b0..9 construct=4 cells=5 natural=3000 \
                 target=5000 surplus=2000 sites=2 3.7.3",
            ),
        ]
    }

    /// Collapse the source-level line continuations the fixtures are wrapped with.
    fn expected(raw: &str) -> String {
        let mut collapsed = String::new();
        let mut pending_space = false;
        for piece in raw.split_whitespace() {
            if pending_space {
                collapsed.push(' ');
            }
            collapsed.push_str(piece);
            pending_space = true;
        }
        collapsed
    }

    #[test]
    fn every_fact_renders_exactly() {
        for (site, fact, wanted) in every_rendering() {
            let mut trace = Trace::with_categories(Categories::ALL);
            trace.push(site, fact);
            let rendered = format!("{}", trace.events()[0]);

            assert_eq!(expected(&rendered), expected(wanted));
            assert!(rendered.len() > KIND_WIDTH);
        }
    }

    #[test]
    fn the_kind_column_is_padded_to_a_fixed_width() {
        for (site, fact, _) in every_rendering() {
            let mut trace = Trace::with_categories(Categories::ALL);
            let kind = fact.kind();
            trace.push(site, fact);
            let rendered = format!("{}", trace.events()[0]);
            assert!(rendered.starts_with(kind));
            let padded = rendered.get(..KIND_WIDTH).unwrap_or_default();
            assert_eq!(padded.trim_end(), kind);
        }
    }

    #[test]
    fn a_trace_renders_a_header_and_one_numbered_line_per_event() {
        let mut trace = Trace::with_categories(Categories::ALL);
        for (site, fact, _) in every_rendering() {
            trace.push(site, fact);
        }
        let rendered = format!("{trace}");
        let mut lines = rendered.lines();
        assert_eq!(
            lines.next(),
            Some("jlreq.trace/1 events=32 categories=0x3ffff truncated=0")
        );
        for (ordinal, line) in lines.enumerate() {
            let wanted = format!("{ordinal:04} ");
            assert!(line.starts_with(&wanted));
            assert_eq!(line.trim_end(), line);
        }
        assert!(rendered.ends_with('\n'));
    }

    #[test]
    fn an_empty_trace_renders_its_header_alone() {
        let trace = Trace::with_categories(Categories::NONE);
        let rendered = format!("{trace}");
        assert_eq!(
            rendered,
            format!("{FORMAT} events=0 categories=0x0000 truncated=0\n")
        );
    }

    #[test]
    fn a_truncated_trace_says_so_in_its_header() {
        let mut trace = Trace::with_categories(Categories::ALL);
        trace.set_max_events(0);
        trace.push(
            Site::paragraph(0..1, 0..3),
            Fact::SearchCandidateRefused { candidate: 0 },
        );
        let rendered = format!("{trace}");
        assert!(rendered.contains("truncated=1"));
        assert!(rendered.contains("events=0"));
    }

    /// Every variant the vocabulary fixture holds must also be rendered here.
    ///
    /// The vocabulary fixture is itself held complete by a wildcard-free match, so this makes the two fixtures rise and fall together: a new variant cannot reach the rendering untested by being added to only one of them.
    #[test]
    fn the_rendering_fixture_covers_every_variant_the_vocabulary_holds() {
        let rendered: Vec<&str> = every_rendering()
            .iter()
            .map(|(_, fact, _)| fact.kind())
            .collect();
        for fact in super::super::tests::every_fact() {
            assert!(
                rendered.contains(&fact.kind()),
                "a variant is in the vocabulary fixture but not the rendering fixture"
            );
        }
    }

    #[test]
    fn a_rule_address_renders_in_the_published_grammar() {
        assert_eq!(format!("{}", rule_address::SECTION_3_8_3), "3.8.3");
        assert_eq!(
            format!("{}", rule_address::table_cell(rule_address::TABLE_1, 5, 5)),
            "B.1@cl-05,cl-05"
        );
    }

    #[test]
    fn an_empty_site_at_the_largest_offset_preserves_both_endpoints() {
        let end = usize::MAX;
        let site = Site::paragraph(end..end, 0..0);
        assert_eq!(format!("{site}"), format!("P   c{end}..{end} b0..0"));
    }

    #[test]
    fn a_site_names_a_single_cluster_without_a_range() {
        assert_eq!(
            format!("{}", Site::paragraph(4..5, 12..15)),
            "P   c4 b12..15"
        );
        assert_eq!(
            format!("{}", Site::on_line(11, 4..9, 12..27)),
            "L11 c4..9 b12..27"
        );
    }
}
