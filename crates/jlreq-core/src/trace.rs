// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Why the composer reached the layout it reached.
//!
//! A [`Layout`](crate::Layout) states the answer and a [`Diagnostic`](crate::Diagnostic) states the few conditions a program is expected to branch on.
//! Neither states the work:
//! the break candidates that were weighed and rejected, the mojikumi (文字組み) table cell that produced an amount, the rung of the adjustment ladder that absorbed a line's surplus.
//! That intermediate state is discarded when the layout is built, and it is exactly what a reader needs when the output is legal but unexpected.
//!
//! A [`Trace`] records it.
//! Recording is opted into per call — [`compose`](crate::compose) and [`Composer::compose`](crate::Composer::compose) run the same code with a sink that is off — so there is one implementation rather than a traced one and a plain one.
//!
//! The trace is not part of the compatibility contract.
//! Event shapes, their order, and their rendering may change in any release; `docs/adr/0028` states why that is the right trade for this channel and why an event is not a second carrier of a diagnostic's fact.

use alloc::vec::Vec;
use core::ops::Range;

mod render;

#[cfg(kani)]
mod kani_laws;

use crate::axis::{BlockExtent, BlockOffset, ExactBlockExtent, InlineExtent, InlineOffset};
use crate::construct::RubyKind;
pub use crate::generated::RuleAddress;
use crate::generated::rule_address;
use crate::layout::CoordinateTransform;
use crate::model::WritingMode;
use crate::paragraph::Alignment;

/// Which families of decision a [`Trace`] records.
///
/// The two quadratic families — every considered break pair, and every placed cluster —
/// are outside [`Categories::DEFAULT`], because a paragraph large enough to be worth investigating produces more of them than anyone can read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Categories(u32);

impl Categories {
    /// Record nothing.
    pub const NONE: Self = Self(0x0000);
    /// Paragraph-wide preparation.
    pub const PREPARE: Self = Self(0x0001);
    /// The outcome of the line-breaking search.
    pub const SEARCH: Self = Self(0x0002);
    /// Every break pair the search weighed.
    /// Quadratic in the candidate count.
    pub const SEARCH_CANDIDATES: Self = Self(0x0004);
    /// Kinsoku (禁則) legality at a boundary.
    pub const KINSOKU: Self = Self(0x0008);
    /// Mojikumi (文字組み) spacing lookups.
    pub const SPACING: Self = Self(0x0010);
    /// The reduction half of the adjustment ladder.
    pub const REDUCE: Self = Self(0x0020);
    /// The expansion half of the adjustment ladder.
    pub const EXPAND: Self = Self(0x0040);
    /// Hanging punctuation (ぶら下げ, burasage).
    pub const HANGING: Self = Self(0x0080);
    /// Ruby (ルビ) distribution and overhang.
    pub const RUBY: Self = Self(0x0100);
    /// Warichu (割注), furiwake (振分け), jidori (字取り), and tate-chu-yoko (縦中横).
    pub const STRUCTURE: Self = Self(0x0200);
    /// Line geometry as it is finished.
    pub const PLACE: Self = Self(0x0400);
    /// Every placed cluster.
    /// Linear in the cluster count.
    pub const PLACE_CLUSTERS: Self = Self(0x0800);
    /// How each cluster's character class was decided.
    /// Linear in the cluster count.
    pub const CLASSIFY: Self = Self(0x1000);
    /// Tab (タブ) stop resolution.
    pub const TABS: Self = Self(0x2000);
    /// Widow (ウィドウ) adjustment of a paragraph's last line.
    pub const WIDOW: Self = Self(0x4000);
    /// Emphasis dots (圏点), reference marks (合印) and scripts (上付き・下付き).
    pub const ORNAMENT: Self = Self(0x8000);
    /// Jidori (字取り), where a run is set to a stated number of cells.
    pub const JIDORI: Self = Self(0x1_0000);
    /// The conditional space §3.1.2 puts inside a full-em advance.
    pub const TRIM: Self = Self(0x2_0000);

    /// Every family whose event count stays proportional to lines times sites.
    ///
    /// The three per-input families are outside it — every considered break pair, every placed cluster, every classified cluster — because a paragraph large enough to be worth investigating produces more of them than anyone can read.
    pub const DEFAULT: Self = Self(0x3_e7fb);
    /// Every family, including the three per-input ones.
    pub const ALL: Self = Self(0x3_ffff);

    /// The union of two sets.
    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// This set without the members of `other`.
    #[must_use]
    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    /// Whether every member of `other` is a member of this set.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Whether this set has no members.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The set as its bit pattern, for rendering and for round-tripping a selection.
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.0
    }
}

/// Which stage of composition is speaking.
///
/// The ladder and ruby helpers are reached from three places: preparation builds paragraph-wide prefix sums and calls them with a boundary of zero for every cluster,
/// the search calls them to measure a candidate line, and placement calls them for the line it is actually setting.
/// Only the last has the frame of reference a site event claims, so the phase decides which families may speak.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    Prepare,
    Search,
    Placement,
}

/// Where in the caller's input a decision belongs.
///
/// Cluster ordinals index the shaped-text slice; bytes are UTF-8 offsets into the paragraph's own source, as every core position is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    pub(crate) line: Option<u32>,
    pub(crate) clusters: Range<usize>,
    pub(crate) bytes: Range<usize>,
}

impl Site {
    /// The line ordinal this decision belongs to, or None outside line placement.
    #[must_use]
    pub const fn line(&self) -> Option<u32> {
        self.line
    }

    /// The shaped-text cluster ordinals the decision covers.
    #[must_use]
    pub fn clusters(&self) -> Range<usize> {
        self.clusters.clone()
    }

    /// The source UTF-8 byte range the decision covers.
    #[must_use]
    pub fn bytes(&self) -> Range<usize> {
        self.bytes.clone()
    }

    pub(crate) const fn paragraph(clusters: Range<usize>, bytes: Range<usize>) -> Self {
        Self {
            line: None,
            clusters,
            bytes,
        }
    }

    pub(crate) const fn on_line(line: u32, clusters: Range<usize>, bytes: Range<usize>) -> Self {
        Self {
            line: Some(line),
            clusters,
            bytes,
        }
    }
}

/// What the line-break search charges a line, or an arrangement of lines, as the pair it compares.
///
/// `docs/decisions/line-break-cost.md` states how each component is computed.
/// The derived order is the search's own: the arrangement that runs less far past the measure is the cheaper whatever the rest of it costs, and `rest` decides only between two arrangements that run equally far.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[non_exhaustive]
pub struct SearchCost {
    /// How far the lines run past the measure, added up, in the paragraph's own length unit.
    pub overrun: u64,
    /// Everything else the lines are charged: how far each falls short of the measure, squared and weighted, and the charges for a discretionary break, a divided warichu (割注), a divided formula and a widow, in units of 1/518,400 of a squared em.
    pub rest: u64,
}

/// One recorded decision.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Fact {
    /// The paragraph's shape, as composition begins.
    ParagraphPrepared {
        /// Shaped clusters in the paragraph.
        clusters: usize,
        /// Break candidates the search may use.
        candidates: usize,
        /// Typed inline structures lowered into the paragraph.
        constructs: usize,
        /// Whether every cluster is ordinary enough for the indexed fast measurement.
        fast_measure: bool,
        /// The measure, in caller units.
        line_extent: InlineExtent,
        /// The paragraph's writing mode.
        writing_mode: WritingMode,
        /// The paragraph's alignment.
        alignment: Alignment,
    },
    /// One break pair the search weighed, and what it cost.
    ///
    /// The natural and the reduced width are both here, so the reduction capacity the search assumed for this line is their difference.
    /// That is why the ladder stays quiet while the search runs: it would be restating a subtraction.
    SearchCandidate {
        /// The break candidate the trial line starts at.
        start_candidate: usize,
        /// The break candidate the trial line ends at.
        end_candidate: usize,
        /// The line's width before any reduction.
        natural_width: i64,
        /// The line's width once the available reduction is spent.
        reduced_width: i64,
        /// The measure.
        available: i64,
        /// Measure minus reduced width; negative when the line does not fit.
        delta: i64,
        /// How far the line falls short of the measure, in parts, 720 to the paragraph's em, rounded; zero when it does not fall short.
        shortfall: u64,
        /// What that shortfall costs: its square, weighted for a line that is not the last.
        badness: u64,
        /// The charge for breaking at an author's discretionary opportunity.
        discretionary: u64,
        /// The charge for breaking inside a warichu (割注).
        warichu: u64,
        /// The charge for breaking inside a formula.
        formula: u64,
        /// The charge for leaving too little on the final line.
        widow: u64,
        /// What this line alone costs: its overrun, and its badness plus its charges.
        edge_cost: SearchCost,
        /// What reaching the end of this trial line through this start costs, whether or not the pair is kept.
        total_cost: SearchCost,
        /// Whether this trial line would end the paragraph.
        is_last: bool,
        /// Whether this pair became the best known way to reach its end.
        accepted: bool,
    },
    /// A candidate the search skipped without weighing, because kinsoku (禁則) refuses it.
    SearchCandidateRefused {
        /// The break candidate.
        candidate: usize,
    },
    /// The search stopped extending a line leftward because no earlier start can win.
    SearchBoundStop {
        /// The break candidate the abandoned trial line starts at.
        start_candidate: usize,
        /// The break candidate the trial line ends at.
        end_candidate: usize,
        /// The narrowest this line, or a line from any start still to be weighed for this end, could be made: the floor `docs/decisions/line-break-cost.md` prunes on.
        minimum_width: i64,
        /// The measure.
        available: i64,
        /// The best known cost of reaching this end.
        best_cost: SearchCost,
    },
    /// The search was refused before it finished, having charged its whole budget.
    SearchRefused {
        /// What the search had charged when it was refused.
        charged: usize,
        /// The budget it was held to.
        limit: usize,
    },
    /// One line the search settled on.
    LineChosen {
        /// The line ordinal, counting from zero.
        line: u32,
        /// The break candidate the line starts at.
        start_candidate: usize,
        /// The break candidate the line ends at.
        end_candidate: usize,
        /// The cost the search charged for this line alone.
        edge_cost: SearchCost,
    },
    /// How much a line has to give or take, and how it was allowed to.
    LineFit {
        /// Whether this line ends the paragraph, which decides whether it justifies.
        is_last: bool,
        /// What the line's content occupies before any adjustment.
        content_width: i64,
        /// The measure.
        available: i64,
        /// Measure minus content; negative when the line must be reduced.
        remaining: i64,
        /// Base clusters on the line.
        cluster_count: usize,
        /// Whether the line is justified rather than set at its natural width.
        justify: bool,
        /// What the ladder is asked to absorb: negative to reduce, positive to expand.
        need: i64,
        /// The offset the alignment applies before anything is placed.
        alignment_offset: i64,
    },
    /// The mojikumi (文字組み) spacing at one boundary, and where it came from.
    ///
    /// `applied` is the amount composition used.
    /// `before_term` and `after_term` are the two halves of the Table 1 cell that the class pair selects; when their sum differs from `applied`, a construct — a tate-chu-yoko (縦中横) or a formula — stated the spacing instead, and the difference is the whole explanation.
    BoundarySpace {
        /// The class of the cluster before the boundary.
        before_class: u8,
        /// The class of the cluster after it.
        after_class: u8,
        /// The inline size the leading term is scaled against.
        before_size: i32,
        /// The inline size the trailing term is scaled against.
        after_size: i32,
        /// Whether the leading occurrence is set solid, suppressing its term.
        before_solid: bool,
        /// Whether the trailing occurrence is set solid, suppressing its term.
        after_solid: bool,
        /// The cell's leading term, already scaled.
        before_term: i32,
        /// The cell's trailing term, already scaled.
        after_term: i32,
        /// The spacing composition actually used at this boundary.
        applied: i32,
    },
    /// One boundary the reduction half of the ladder may take from.
    ReductionSite {
        /// The boundary's ordinal within the line.
        boundary: usize,
        /// The proportional weight this boundary carries.
        weight: i32,
        /// The most that may be taken here.
        capacity: i32,
        /// The rung of the ladder this site belongs to.
        stage: u8,
        /// Whether the site is taken whole rather than shared proportionally.
        discrete: bool,
    },
    /// One rung of the reduction ladder, and what it absorbed.
    ReductionStage {
        /// The rung.
        stage: u8,
        /// What still had to be absorbed when the rung was reached.
        need: i64,
        /// What the rung's whole-site takes absorbed before anything was shared.
        discrete_taken: i64,
        /// What the rung's proportional sites could hold between them.
        capacity: i64,
        /// What the rung actually took.
        taken: i64,
        /// What was left for the next rung.
        remaining: i64,
    },
    /// One boundary the expansion half of the ladder may give to.
    ExpansionSite {
        /// The boundary's ordinal within the line.
        boundary: usize,
        /// The proportional weight this boundary carries.
        weight: i32,
        /// The ceiling on this boundary, where the tables state one.
        cap: Option<i32>,
        /// The rung the ceiling belongs to, where there is one.
        stage: Option<u8>,
        /// Whether the boundary may take a share of what no ceiling absorbed.
        residual: bool,
    },
    /// One rung of the expansion ladder, and what it absorbed.
    ExpansionStage {
        /// The rung.
        stage: u8,
        /// Boundaries the rung distributed across.
        sites: usize,
        /// What those boundaries could hold between them.
        capacity: i64,
        /// What the rung actually gave.
        taken: i64,
        /// What was left for the next rung.
        remaining: i64,
    },
    /// What no ceiling could absorb, spread across the boundaries that accept a residue.
    ExpansionResidual {
        /// Boundaries the residue was spread across.
        sites: usize,
        /// The residue.
        amount: i64,
    },
    /// Punctuation hung past the measure rather than forcing another rung.
    Hanging {
        /// What the line occupies before hanging.
        occupied: i64,
        /// The measure.
        available: i64,
        /// What was hung.
        amount: i64,
    },
    /// How one cluster's character class was decided.
    ///
    /// A class is a function of an *occurrence* ([ADR 0008](https://github.com/34dipity/jlreq/blob/main/docs/adr/0008-classification-is-a-function-of-an-occurrence.md)),
    /// so the same code point can be two classes in one paragraph: the frame the caller declared narrows five of them, and a cluster inside a construct is reclassified to that construct's own class whatever it would otherwise be.
    /// Every published reading about classification — the ambiguous context, the unlisted code point, the compatibility ideograph, the qualified grouped numeral — is answered here and nowhere else, and the answer was unreadable from outside until this event.
    ClusterClassified {
        /// The cluster.
        ordinal: usize,
        /// The class it composes under.
        class: u8,
        /// The class its own code point carries, where a construct overrode it.
        listed: Option<u8>,
        /// The construct that overrode it, where one did.
        construct: Option<usize>,
    },
    /// §3.1.2's conditional space, found inside an advance the caller supplied.
    FrameTrimmed {
        /// The cluster.
        ordinal: usize,
        /// The advance the caller gave.
        supplied: i32,
        /// The half em §3.1.2 calls the character's intrinsic width.
        intrinsic: i32,
        /// What was taken off the leading side.
        before: i32,
        /// What was taken off the trailing side.
        after: i32,
    },
    /// A ruby (ルビ) run, and the arithmetic its placement starts from.
    RubyPlanned {
        /// The construct.
        construct: usize,
        /// Which of §3.3's three positionings governs it.
        kind: RubyKind,
        /// Clusters of base text the reading annotates.
        base_clusters: usize,
        /// Clusters of reading.
        annotation_clusters: usize,
        /// How wide the base text is on this line.
        base_width: i64,
        /// How wide the reading is.
        annotation_width: i64,
        /// Base width less reading width, floored at zero: the room the reading is distributed inside when it is the shorter of the two.
        surplus: i64,
    },
    /// What §3.3.8 let a reading hang over its neighbors, and what it took.
    RubyOverhang {
        /// The construct.
        construct: usize,
        /// The most §3.3.8 permits before the base text.
        before_allowance: i32,
        /// The most it permits after.
        after_allowance: i32,
        /// What the reading actually hangs before the base text.
        before_taken: i32,
        /// What it actually hangs after.
        after_taken: i32,
    },
    /// A tab (タブ) that carried the line's cursor to a stop.
    TabResolved {
        /// The cluster holding the tab character.
        ordinal: usize,
        /// The stop it reached, in the caller's own declaration order.
        stop: Option<usize>,
        /// Where the cursor stood.
        from: i64,
        /// Where the stop put it.
        to: i64,
        /// The advance the tab was charged, which is the distance between them.
        advance: InlineExtent,
    },
    /// §3.5.4's widow adjustment, and whether the second arrangement was taken.
    ///
    /// The section states an *intent* rather than a constraint, and its own figures buy a short last line off by shortening the line above it.
    /// So the paragraph is arranged once without the minimum and, where the last line falls short, again with it — and the second arrangement is taken only where it reaches the minimum with the same number of lines.
    /// This event is both passes in one line.
    WidowPass {
        /// The minimum the caller asked for.
        minimum: usize,
        /// What the first arrangement left on the last line.
        natural_clusters: usize,
        /// Lines in the first arrangement.
        natural_lines: usize,
        /// What the second arrangement leaves there.
        bought_clusters: usize,
        /// Lines in the second arrangement.
        bought_lines: usize,
        /// Whether the second arrangement was taken.
        bought: bool,
    },
    /// Emphasis dots (圏点) set beside a run.
    Emphasis {
        /// The construct.
        construct: usize,
        /// Marks placed, one per ornamented character complex.
        marks: usize,
        /// The size each mark is set at.
        size: InlineExtent,
    },
    /// A reference mark (合印) set beside its text.
    ReferenceMark {
        /// The construct.
        construct: usize,
        /// The mark's inline extent.
        advance: InlineExtent,
        /// The size it is set at.
        size: InlineExtent,
    },
    /// A superscript or subscript (上付き・下付き) set beside its text.
    Script {
        /// The construct.
        construct: usize,
        /// Whether it stands on the mirrored side of the line.
        mirrored: bool,
        /// The script's inline extent.
        advance: InlineExtent,
        /// The size it is set at.
        size: InlineExtent,
    },
    /// Jidori (字取り): a run set to a stated number of the paragraph's own cells.
    Jidori {
        /// The construct.
        construct: usize,
        /// The cells the caller asked the run to occupy.
        cells: u16,
        /// What the run occupies before any space is inserted.
        natural: i64,
        /// What the cells come to.
        target: i64,
        /// Target less natural, floored at zero.
        surplus: i64,
        /// Boundaries the surplus was spread across.
        /// Zero means it all fell after the run's last character, because no interior boundary may open.
        sites: usize,
    },
    /// A warichu (割注) block, and how its two sublines were cut.
    Warichu {
        /// The inline extent of the first subline.
        first_width: InlineExtent,
        /// The inline extent of the second.
        second_width: InlineExtent,
        /// What the block occupies on the line.
        advance: InlineExtent,
    },
    /// A furiwake (振分け) block, and the lanes its text was split across.
    Furiwake {
        /// The declared column count.
        columns: u16,
        /// The lanes the text actually filled.
        lanes: usize,
        /// The gap set between lanes.
        line_gap: BlockExtent,
        /// What the block occupies on the line.
        advance: InlineExtent,
        /// The block-axis demand the block makes of the line.
        block_extent: BlockExtent,
    },
    /// A tate-chu-yoko (縦中横) group set upright inside vertical writing.
    TateChuYoko {
        /// Clusters in the group.
        members: usize,
        /// What the group would occupy set horizontally.
        horizontal_width: ExactBlockExtent,
        /// The block-axis demand it makes of the line.
        block_extent: BlockExtent,
    },
    /// One placed cluster.
    ClusterPlaced {
        /// The shaped-text ordinal.
        ordinal: usize,
        /// The logical inline coordinate.
        inline: InlineOffset,
        /// The logical block coordinate.
        block: BlockOffset,
        /// The placed inline advance.
        advance: InlineExtent,
        /// The local transform needed before drawing.
        transform: CoordinateTransform,
    },
    /// One line's finished geometry.
    LineFinished {
        /// The line's logical inline origin.
        inline_origin: InlineOffset,
        /// The line's logical block origin.
        block_origin: BlockOffset,
        /// The occupied inline extent, excluding hanging punctuation.
        inline_extent: InlineExtent,
        /// The line's block-axis demand.
        block_extent: BlockExtent,
        /// Base cluster placements emitted.
        clusters: usize,
        /// Ruby, emphasis, reference-mark, and script attachments emitted.
        attachments: usize,
    },
}

impl Fact {
    /// The stable dotted name of this kind of decision.
    ///
    /// The namespace is deliberately disjoint from the product error-code namespaces in `docs/error-codes.md`, so a trace name can never be read as a compatibility key.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match *self {
            Self::ParagraphPrepared { .. } => "prepare.paragraph",
            Self::SearchCandidate { .. } => "search.candidate",
            Self::SearchCandidateRefused { .. } => "search.refused-candidate",
            Self::SearchBoundStop { .. } => "search.bound-stop",
            Self::SearchRefused { .. } => "search.refused",
            Self::LineChosen { .. } => "search.chosen",
            Self::LineFit { .. } => "line.fit",
            Self::BoundarySpace { .. } => "space.boundary",
            Self::ReductionSite { .. } => "reduce.site",
            Self::ReductionStage { .. } => "reduce.stage",
            Self::ExpansionSite { .. } => "expand.site",
            Self::ExpansionStage { .. } => "expand.stage",
            Self::ExpansionResidual { .. } => "expand.residual",
            Self::Hanging { .. } => "hang.line-end",
            Self::ClusterClassified { .. } => "classify.cluster",
            Self::FrameTrimmed { .. } => "trim.frame",
            Self::RubyPlanned { .. } => "ruby.plan",
            Self::RubyOverhang { .. } => "ruby.overhang",
            Self::TabResolved { .. } => "tab.stop",
            Self::WidowPass { .. } => "widow.pass",
            Self::Emphasis { .. } => "ornament.emphasis",
            Self::ReferenceMark { .. } => "ornament.reference-mark",
            Self::Script { .. } => "ornament.script",
            Self::Jidori { .. } => "jidori.run",
            Self::Warichu { .. } => "warichu.block",
            Self::Furiwake { .. } => "furiwake.block",
            Self::TateChuYoko { .. } => "tcy.group",
            Self::ClusterPlaced { .. } => "place.cluster",
            Self::LineFinished { .. } => "line.finished",
        }
    }

    /// The family this decision belongs to.
    #[must_use]
    pub const fn category(&self) -> Categories {
        match *self {
            Self::ParagraphPrepared { .. } => Categories::PREPARE,
            Self::SearchCandidate { .. } | Self::SearchBoundStop { .. } => {
                Categories::SEARCH_CANDIDATES
            },
            Self::SearchCandidateRefused { .. } => Categories::KINSOKU,
            Self::SearchRefused { .. } | Self::LineChosen { .. } => Categories::SEARCH,
            Self::LineFit { .. } | Self::LineFinished { .. } => Categories::PLACE,
            Self::BoundarySpace { .. } => Categories::SPACING,
            Self::ReductionSite { .. } | Self::ReductionStage { .. } => Categories::REDUCE,
            Self::ExpansionSite { .. }
            | Self::ExpansionStage { .. }
            | Self::ExpansionResidual { .. } => Categories::EXPAND,
            Self::Hanging { .. } => Categories::HANGING,
            Self::ClusterClassified { .. } => Categories::CLASSIFY,
            Self::FrameTrimmed { .. } => Categories::TRIM,
            Self::RubyPlanned { .. } | Self::RubyOverhang { .. } => Categories::RUBY,
            Self::TabResolved { .. } => Categories::TABS,
            Self::WidowPass { .. } => Categories::WIDOW,
            Self::Emphasis { .. } | Self::ReferenceMark { .. } | Self::Script { .. } => {
                Categories::ORNAMENT
            },
            Self::Jidori { .. } => Categories::JIDORI,
            Self::Warichu { .. } | Self::Furiwake { .. } | Self::TateChuYoko { .. } => {
                Categories::STRUCTURE
            },
            Self::ClusterPlaced { .. } => Categories::PLACE_CLUSTERS,
        }
    }

    /// The rule that states this decision, where one does.
    ///
    /// Bookkeeping about the engine's own work has no address, and says so rather than borrowing a nearby one.
    #[must_use]
    pub const fn jlreq(&self) -> Option<RuleAddress> {
        match *self {
            Self::ParagraphPrepared { .. }
            | Self::SearchRefused { .. }
            | Self::LineChosen { .. }
            | Self::ClusterPlaced { .. } => None,
            Self::SearchCandidate { .. }
            | Self::SearchBoundStop { .. }
            | Self::LineFit { .. }
            | Self::LineFinished { .. } => Some(rule_address::SECTION_3_8_1),
            Self::SearchCandidateRefused { .. } => Some(rule_address::SECTION_C),
            Self::BoundarySpace {
                before_class,
                after_class,
                ..
            } => Some(rule_address::table_cell(
                rule_address::TABLE_1,
                before_class,
                after_class,
            )),
            Self::ReductionSite { .. } | Self::ReductionStage { .. } => {
                Some(rule_address::SECTION_3_8_3)
            },
            Self::ExpansionSite { .. }
            | Self::ExpansionStage { .. }
            | Self::ExpansionResidual { .. } => Some(rule_address::SECTION_3_8_4),
            Self::Hanging { .. } => Some(rule_address::SECTION_2_5_1),
            Self::Warichu { .. } => Some(rule_address::SECTION_3_4_1),
            Self::Furiwake { .. } => Some(rule_address::SECTION_3_7_2),
            Self::TateChuYoko { .. } => Some(rule_address::SECTION_3_2_5),
            Self::ClusterClassified { .. } => Some(rule_address::SECTION_3_9_2),
            Self::FrameTrimmed { .. } => Some(rule_address::SECTION_3_1_2),
            Self::RubyPlanned { kind, .. } => Some(match kind {
                RubyKind::Mono => rule_address::SECTION_3_3_5,
                RubyKind::Group => rule_address::SECTION_3_3_6,
                RubyKind::Jukugo => rule_address::SECTION_3_3_7,
            }),
            Self::RubyOverhang { .. } => Some(rule_address::SECTION_3_3_8),
            Self::TabResolved { .. } => Some(rule_address::SECTION_3_6_2),
            Self::WidowPass { .. } => Some(rule_address::SECTION_3_5_4),
            Self::Emphasis { .. } => Some(rule_address::SECTION_3_3_9),
            Self::ReferenceMark { .. } => Some(rule_address::SECTION_4_2_3),
            Self::Script { .. } => Some(rule_address::SECTION_3_7_1),
            Self::Jidori { .. } => Some(rule_address::SECTION_3_7_3),
        }
    }
}

/// One decision and where it belongs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub(crate) site: Site,
    pub(crate) fact: Fact,
}

impl Event {
    /// Where in the caller's input this decision belongs.
    #[must_use]
    pub const fn site(&self) -> &Site {
        &self.site
    }

    /// The decision itself.
    #[must_use]
    pub const fn fact(&self) -> &Fact {
        &self.fact
    }

    /// The stable dotted name of this kind of decision.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        self.fact.kind()
    }

    /// The family this decision belongs to.
    #[must_use]
    pub const fn category(&self) -> Categories {
        self.fact.category()
    }

    /// The rule that states this decision, where one does.
    #[must_use]
    pub const fn jlreq(&self) -> Option<RuleAddress> {
        self.fact.jlreq()
    }
}

/// A recorded sequence of composition decisions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trace {
    events: Vec<Event>,
    categories: Categories,
    limit: usize,
    phase: Phase,
    truncated: bool,
}

impl Trace {
    /// The default event ceiling.
    ///
    /// Large enough for a chapter, small enough that a pathological paragraph cannot turn a debugging aid into an allocation failure.
    pub const DEFAULT_MAX_EVENTS: usize = 100_000;

    /// A trace recording [`Categories::DEFAULT`].
    #[must_use]
    pub const fn new() -> Self {
        Self::with_categories(Categories::DEFAULT)
    }

    /// A trace recording exactly the named families.
    #[must_use]
    pub const fn with_categories(categories: Categories) -> Self {
        Self {
            events: Vec::new(),
            categories,
            limit: Self::DEFAULT_MAX_EVENTS,
            phase: Phase::Prepare,
            truncated: false,
        }
    }

    /// The families this trace records.
    #[must_use]
    pub const fn categories(&self) -> Categories {
        self.categories
    }

    /// Record a different set of families from here on.
    pub const fn set_categories(&mut self, categories: Categories) {
        self.categories = categories;
    }

    /// The event ceiling.
    #[must_use]
    pub const fn max_events(&self) -> usize {
        self.limit
    }

    /// Set the event ceiling.
    pub fn set_max_events(&mut self, limit: usize) {
        self.limit = limit;
        if self.events.len() > limit {
            self.events.truncate(limit);
            self.truncated = true;
        }
    }

    /// The recorded decisions, in the order the composer reached them.
    #[must_use]
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// Whether the ceiling was reached and later decisions were dropped.
    #[must_use]
    pub const fn is_truncated(&self) -> bool {
        self.truncated
    }

    /// Empty the buffer, keeping the configuration and the allocation.
    pub fn clear(&mut self) {
        self.events.clear();
        self.truncated = false;
        self.phase = Phase::Prepare;
    }

    /// Take the recorded decisions, leaving an empty configured trace behind.
    #[must_use]
    pub fn take_events(&mut self) -> Vec<Event> {
        self.truncated = false;
        core::mem::take(&mut self.events)
    }

    /// A sink that records nothing and allocates nothing.
    pub(crate) const fn off() -> Self {
        Self {
            events: Vec::new(),
            categories: Categories::NONE,
            limit: 0,
            phase: Phase::Prepare,
            truncated: false,
        }
    }

    /// The one branch an instrumentation site pays when tracing is off.
    pub(crate) const fn wants(&self, category: Categories) -> bool {
        self.categories.contains(category) && self.phase_admits(category)
    }

    pub(crate) fn push(&mut self, site: Site, fact: Fact) {
        if self.events.len() >= self.limit {
            self.truncated = true;
            return;
        }
        self.events.push(Event { site, fact });
    }

    pub(crate) const fn enter(&mut self, phase: Phase) {
        self.phase = phase;
    }

    /// Outside placement the ladder helpers measure rather than set, so a site event from them would name a boundary that is not a line's.
    /// The search's own candidate events carry both the natural and the reduced width, so the capacity the search assumed remains readable as their difference.
    const fn phase_admits(&self, category: Categories) -> bool {
        match self.phase {
            Phase::Prepare => {
                category.contains(Categories::PREPARE)
                    || category.contains(Categories::KINSOKU)
                    || category.contains(Categories::CLASSIFY)
            },

            Phase::Search => {
                category.contains(Categories::SEARCH)
                    || category.contains(Categories::SEARCH_CANDIDATES)
                    || category.contains(Categories::KINSOKU)
                    || category.contains(Categories::WIDOW)
            },
            Phase::Placement => true,
        }
    }
}

impl Default for Trace {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::{Categories, Fact, Phase, RubyKind, SearchCost, Site, Trace};
    use crate::axis::{BlockExtent, BlockOffset, ExactBlockExtent, InlineExtent, InlineOffset};
    use crate::generated::rule_address;
    use crate::model::WritingMode;
    use crate::paragraph::Alignment;

    fn prepared() -> Fact {
        Fact::ParagraphPrepared {
            clusters: 3,
            candidates: 2,
            constructs: 0,
            fast_measure: true,
            line_extent: InlineExtent::from_units(4_000),
            writing_mode: WritingMode::HorizontalTb,
            alignment: Alignment::Justify,
        }
    }

    fn chosen() -> Fact {
        Fact::LineChosen {
            line: 0,
            start_candidate: 0,
            end_candidate: 2,
            edge_cost: SearchCost {
                overrun: 0,
                rest: 17,
            },
        }
    }

    /// One instance of every variant, so a new one cannot be added without being named here, in `kind`, in `category`, and in `jlreq`.
    pub(super) fn every_fact() -> [Fact; 29] {
        let [
            search_candidate,
            search_candidate_refused,
            search_bound_stop,
            search_refused,
        ] = search_fact_fixtures();
        let [line_fit, boundary_space] = line_fit_fact_fixtures();
        let [
            reduction_site,
            reduction_stage,
            expansion_site,
            expansion_stage,
            expansion_residual,
            hanging,
        ] = adjustment_fact_fixtures();
        let [
            warichu,
            furiwake,
            tate_chu_yoko,
            cluster_placed,
            line_finished,
        ] = placement_fact_fixtures();
        let [cluster_classified, frame_trimmed] = input_fact_fixtures();
        let [ruby_planned, ruby_overhang] = ruby_fact_fixtures();
        let [tab_resolved, widow_pass] = flow_fact_fixtures();
        let [emphasis, reference_mark, script, jidori] = inline_fact_fixtures();
        [
            prepared(),
            search_candidate,
            search_candidate_refused,
            search_bound_stop,
            search_refused,
            chosen(),
            line_fit,
            boundary_space,
            reduction_site,
            reduction_stage,
            expansion_site,
            expansion_stage,
            expansion_residual,
            hanging,
            warichu,
            furiwake,
            tate_chu_yoko,
            cluster_placed,
            line_finished,
            cluster_classified,
            frame_trimmed,
            ruby_planned,
            ruby_overhang,
            tab_resolved,
            widow_pass,
            emphasis,
            reference_mark,
            script,
            jidori,
        ]
    }

    fn search_fact_fixtures() -> [Fact; 4] {
        [
            Fact::SearchCandidate {
                start_candidate: 0,
                end_candidate: 2,
                natural_width: 4_100,
                reduced_width: 3_900,
                available: 4_000,
                delta: 100,
                shortfall: 2,
                badness: 3,
                discretionary: 5_184_000,
                warichu: 5,
                formula: 7,
                widow: 11,
                edge_cost: SearchCost {
                    overrun: 0,
                    rest: 5_184_026,
                },
                total_cost: SearchCost {
                    overrun: 0,
                    rest: 5_184_026,
                },
                is_last: false,
                accepted: true,
            },
            Fact::SearchCandidateRefused { candidate: 3 },
            Fact::SearchBoundStop {
                start_candidate: 1,
                end_candidate: 4,
                minimum_width: 4_200,
                available: 4_000,
                best_cost: SearchCost {
                    overrun: 0,
                    rest: 19,
                },
            },
            Fact::SearchRefused {
                charged: 64,
                limit: 64,
            },
        ]
    }

    fn line_fit_fact_fixtures() -> [Fact; 2] {
        [
            Fact::LineFit {
                is_last: true,
                content_width: 3_900,
                available: 4_000,
                remaining: 100,
                cluster_count: 4,
                justify: false,
                need: 0,
                alignment_offset: 0,
            },
            Fact::BoundarySpace {
                before_class: 1,
                after_class: 27,
                before_size: 1_000,
                after_size: 1_000,
                before_solid: false,
                after_solid: true,
                before_term: 0,
                after_term: 250,
                applied: 250,
            },
        ]
    }

    fn adjustment_fact_fixtures() -> [Fact; 6] {
        [
            Fact::ReductionSite {
                boundary: 2,
                weight: 1_000,
                capacity: 250,
                stage: 3,
                discrete: false,
            },
            Fact::ReductionStage {
                stage: 3,
                need: 300,
                discrete_taken: 50,
                capacity: 250,
                taken: 250,
                remaining: 0,
            },
            Fact::ExpansionSite {
                boundary: 1,
                weight: 1_000,
                cap: Some(250),
                stage: Some(2),
                residual: false,
            },
            Fact::ExpansionStage {
                stage: 2,
                sites: 1,
                capacity: 250,
                taken: 250,
                remaining: 0,
            },
            Fact::ExpansionResidual {
                sites: 2,
                amount: 40,
            },
            Fact::Hanging {
                occupied: 4_250,
                available: 4_000,
                amount: 250,
            },
        ]
    }

    fn placement_fact_fixtures() -> [Fact; 5] {
        [
            Fact::Warichu {
                first_width: InlineExtent::from_units(1_500),
                second_width: InlineExtent::from_units(1_500),
                advance: InlineExtent::from_units(1_500),
            },
            Fact::Furiwake {
                columns: 3,
                lanes: 3,
                line_gap: BlockExtent::from_units(100),
                advance: InlineExtent::from_units(2_000),
                block_extent: BlockExtent::from_units(3_200),
            },
            Fact::TateChuYoko {
                members: 2,
                horizontal_width: ExactBlockExtent::from_units(1_400),
                block_extent: BlockExtent::from_units(1_400),
            },
            Fact::ClusterPlaced {
                ordinal: 5,
                inline: InlineOffset::from_units(4_000),
                block: BlockOffset::from_units(1_000),
                advance: InlineExtent::from_units(1_000),
                transform: crate::layout::CoordinateTransform::RotateClockwise,
            },
            Fact::LineFinished {
                inline_origin: InlineOffset::zero(),
                block_origin: BlockOffset::from_units(1_000),
                inline_extent: InlineExtent::from_units(4_000),
                block_extent: BlockExtent::from_units(1_000),
                clusters: 4,
                attachments: 1,
            },
        ]
    }

    fn input_fact_fixtures() -> [Fact; 2] {
        [
            Fact::ClusterClassified {
                ordinal: 2,
                class: 22,
                listed: Some(19),
                construct: Some(0),
            },
            Fact::FrameTrimmed {
                ordinal: 3,
                supplied: 1_000,
                intrinsic: 500,
                before: 0,
                after: 500,
            },
        ]
    }

    fn ruby_fact_fixtures() -> [Fact; 2] {
        [
            Fact::RubyPlanned {
                construct: 0,
                kind: RubyKind::Mono,
                base_clusters: 2,
                annotation_clusters: 4,
                base_width: 2_000,
                annotation_width: 2_000,
                surplus: 0,
            },
            Fact::RubyOverhang {
                construct: 0,
                before_allowance: 500,
                after_allowance: 250,
                before_taken: 250,
                after_taken: 250,
            },
        ]
    }

    fn flow_fact_fixtures() -> [Fact; 2] {
        [
            Fact::TabResolved {
                ordinal: 4,
                stop: Some(1),
                from: 1_000,
                to: 4_000,
                advance: InlineExtent::from_units(3_000),
            },
            Fact::WidowPass {
                minimum: 2,
                natural_clusters: 1,
                natural_lines: 3,
                bought_clusters: 2,
                bought_lines: 3,
                bought: true,
            },
        ]
    }

    fn inline_fact_fixtures() -> [Fact; 4] {
        [
            Fact::Emphasis {
                construct: 1,
                marks: 3,
                size: InlineExtent::from_units(500),
            },
            Fact::ReferenceMark {
                construct: 2,
                advance: InlineExtent::from_units(500),
                size: InlineExtent::from_units(500),
            },
            Fact::Script {
                construct: 3,
                mirrored: true,
                advance: InlineExtent::from_units(500),
                size: InlineExtent::from_units(500),
            },
            Fact::Jidori {
                construct: 4,
                cells: 5,
                natural: 3_000,
                target: 5_000,
                surplus: 2_000,
                sites: 2,
            },
        ]
    }

    #[test]
    fn categories_form_a_set() {
        let both = Categories::PREPARE.with(Categories::SEARCH);
        assert!(both.contains(Categories::PREPARE));
        assert!(both.contains(Categories::SEARCH));
        assert!(!both.contains(Categories::KINSOKU));
        assert!(
            both.without(Categories::PREPARE)
                .contains(Categories::SEARCH)
        );
        assert!(
            !both
                .without(Categories::PREPARE)
                .contains(Categories::PREPARE)
        );
        assert!(Categories::NONE.is_empty());
        assert!(!Categories::DEFAULT.is_empty());
        assert_eq!(Categories::NONE.bits(), 0);
    }

    #[test]
    fn the_default_set_omits_exactly_the_per_input_families() {
        assert!(!Categories::DEFAULT.contains(Categories::SEARCH_CANDIDATES));
        assert!(!Categories::DEFAULT.contains(Categories::PLACE_CLUSTERS));
        assert!(!Categories::DEFAULT.contains(Categories::CLASSIFY));
        assert_eq!(
            Categories::DEFAULT,
            Categories::ALL
                .without(Categories::SEARCH_CANDIDATES)
                .without(Categories::PLACE_CLUSTERS)
                .without(Categories::CLASSIFY)
        );
    }

    /// The fixture must hold one of every variant, and the compiler must say so.
    ///
    /// The match below has no wildcard arm, so a new [`Fact`] does not compile until it is given an index here; the assertion then fails until the fixture actually holds one.
    /// Without this the fixture could silently stop covering a variant, and the rendering and namespace tests that read it would quietly narrow.
    #[test]
    fn the_fixture_holds_one_of_every_variant() {
        let mut seen = [false; 29];
        for fact in every_fact() {
            let index = match fact {
                Fact::ParagraphPrepared { .. } => 0,
                Fact::SearchCandidate { .. } => 1,
                Fact::SearchCandidateRefused { .. } => 2,
                Fact::SearchBoundStop { .. } => 3,
                Fact::SearchRefused { .. } => 4,
                Fact::LineChosen { .. } => 5,
                Fact::LineFit { .. } => 6,
                Fact::BoundarySpace { .. } => 7,
                Fact::ReductionSite { .. } => 8,
                Fact::ReductionStage { .. } => 9,
                Fact::ExpansionSite { .. } => 10,
                Fact::ExpansionStage { .. } => 11,
                Fact::ExpansionResidual { .. } => 12,
                Fact::Hanging { .. } => 13,
                Fact::Warichu { .. } => 14,
                Fact::Furiwake { .. } => 15,
                Fact::TateChuYoko { .. } => 16,
                Fact::ClusterPlaced { .. } => 17,
                Fact::LineFinished { .. } => 18,
                Fact::ClusterClassified { .. } => 19,
                Fact::FrameTrimmed { .. } => 20,
                Fact::RubyPlanned { .. } => 21,
                Fact::RubyOverhang { .. } => 22,
                Fact::TabResolved { .. } => 23,
                Fact::WidowPass { .. } => 24,
                Fact::Emphasis { .. } => 25,
                Fact::ReferenceMark { .. } => 26,
                Fact::Script { .. } => 27,
                Fact::Jidori { .. } => 28,
            };
            seen[index] = true;
        }
        assert!(
            seen.iter().all(|covered| *covered),
            "the fixture is missing a variant"
        );
    }

    #[test]
    fn every_fact_states_a_kind_and_a_family() {
        for fact in every_fact() {
            assert_ne!(fact.kind(), "");
            assert!(!fact.category().is_empty());
            assert!(Categories::ALL.contains(fact.category()));
        }
    }

    /// Every kind cites the rule that states its decision, or no rule for engine bookkeeping.
    ///
    /// `xtask vocabulary` proves that a cited address exists.
    /// This table proves the stronger claim that it is the right existing address, including the dynamic Table 1 cell and the ruby kind represented by this fixture.
    #[test]
    fn every_fact_cites_the_rule_that_states_its_decision() {
        let section = Some;
        let expected = [
            None,
            section(rule_address::SECTION_3_8_1),
            section(rule_address::SECTION_C),
            section(rule_address::SECTION_3_8_1),
            None,
            None,
            section(rule_address::SECTION_3_8_1),
            section(rule_address::table_cell(rule_address::TABLE_1, 1, 27)),
            section(rule_address::SECTION_3_8_3),
            section(rule_address::SECTION_3_8_3),
            section(rule_address::SECTION_3_8_4),
            section(rule_address::SECTION_3_8_4),
            section(rule_address::SECTION_3_8_4),
            section(rule_address::SECTION_2_5_1),
            section(rule_address::SECTION_3_4_1),
            section(rule_address::SECTION_3_7_2),
            section(rule_address::SECTION_3_2_5),
            None,
            section(rule_address::SECTION_3_8_1),
            section(rule_address::SECTION_3_9_2),
            section(rule_address::SECTION_3_1_2),
            section(rule_address::SECTION_3_3_5),
            section(rule_address::SECTION_3_3_8),
            section(rule_address::SECTION_3_6_2),
            section(rule_address::SECTION_3_5_4),
            section(rule_address::SECTION_3_3_9),
            section(rule_address::SECTION_4_2_3),
            section(rule_address::SECTION_3_7_1),
            section(rule_address::SECTION_3_7_3),
        ];

        for (fact, address) in every_fact().iter().zip(expected) {
            assert_eq!(
                fact.jlreq(),
                address,
                "{} cites the wrong rule",
                fact.kind()
            );
        }
    }

    /// §3.3 states a positioning per ruby kind, and each one cites its own.
    ///
    /// The kind lives in the event rather than in the variant, so without this the three could silently collapse to one address and nothing would notice.
    #[test]
    fn each_ruby_kind_cites_its_own_positioning() {
        let cited = |kind| {
            Fact::RubyPlanned {
                construct: 0,
                kind,
                base_clusters: 2,
                annotation_clusters: 4,
                base_width: 2_000,
                annotation_width: 2_000,
                surplus: 0,
            }
            .jlreq()
        };
        assert_eq!(cited(RubyKind::Mono), Some(rule_address::SECTION_3_3_5));
        assert_eq!(cited(RubyKind::Group), Some(rule_address::SECTION_3_3_6));
        assert_eq!(cited(RubyKind::Jukugo), Some(rule_address::SECTION_3_3_7));
    }

    #[test]
    fn kinds_are_unique() {
        let facts = every_fact();
        let mut remaining = facts.iter();
        while let Some(fact) = remaining.next() {
            for other in remaining.clone() {
                assert_ne!(fact.kind(), other.kind());
            }
        }
    }

    #[test]
    fn kinds_never_look_like_a_product_error_code() {
        for fact in every_fact() {
            for prefix in [
                "input.",
                "style.",
                "compose.",
                "layout.",
                "option.",
                "font.",
                "document.",
                "limit.",
                "replay.",
                "shaping.",
                "bidi.",
            ] {
                assert!(
                    !fact.kind().starts_with(prefix),
                    "a trace kind collides with a product error-code namespace"
                );
            }
        }
    }

    #[test]
    fn a_disabled_trace_wants_nothing_and_records_nothing() {
        let mut trace = Trace::off();
        assert!(!trace.wants(Categories::PREPARE));
        assert!(!trace.wants(Categories::SEARCH));
        trace.push(Site::paragraph(0..1, 0..3), prepared());
        assert_eq!(trace.events(), &[]);
        assert!(trace.is_truncated());
    }

    #[test]
    fn the_phase_admits_only_what_it_can_speak_for() {
        let mut trace = Trace::new();
        assert!(trace.wants(Categories::PREPARE));
        assert!(!trace.wants(Categories::REDUCE));
        trace.enter(Phase::Search);
        assert!(trace.wants(Categories::SEARCH));
        assert!(trace.wants(Categories::KINSOKU));
        assert!(!trace.wants(Categories::REDUCE));
        assert!(!trace.wants(Categories::PREPARE));
        trace.enter(Phase::Placement);
        assert!(trace.wants(Categories::REDUCE));
        assert!(trace.wants(Categories::PLACE));
    }

    #[test]
    fn the_ceiling_truncates_and_says_so() {
        let mut trace = Trace::new();
        trace.set_max_events(1);
        assert_eq!(trace.max_events(), 1);
        trace.push(Site::paragraph(0..1, 0..3), prepared());
        trace.push(Site::on_line(0, 1..2, 3..6), chosen());
        assert_eq!(trace.events().len(), 1);
        assert!(trace.is_truncated());
        trace.clear();
        assert!(!trace.is_truncated());
        assert_eq!(trace.events(), &[]);
    }

    #[test]
    fn accessors_and_takeback_preserve_every_field() {
        let mut trace = Trace::default();
        assert_eq!(trace.categories(), Categories::DEFAULT);
        trace.set_categories(Categories::ALL);
        assert_eq!(trace.categories(), Categories::ALL);
        trace.push(Site::on_line(2, 0..3, 0..9), chosen());
        let event = &trace.events()[0];
        assert_eq!(event.site().line(), Some(2));
        assert_eq!(event.site().clusters(), 0..3);
        assert_eq!(event.site().bytes(), 0..9);
        assert_eq!(event.fact(), &chosen());
        assert_eq!(event.kind(), "search.chosen");
        assert_eq!(event.category(), Categories::SEARCH);
        assert!(event.jlreq().is_none());
        assert!(prepared().jlreq().is_none());
        let taken = trace.take_events();
        assert_eq!(taken.len(), 1);
        assert_eq!(trace.events(), &[]);
    }

    #[test]
    fn the_event_ceiling_is_the_one_last_set() {
        let mut trace = Trace::new();
        trace.set_max_events(7);
        assert_eq!(trace.max_events(), 7);
        trace.push(Site::paragraph(0..1, 0..3), prepared());
        trace.set_max_events(0);
        assert_eq!(trace.max_events(), 0);
        assert_eq!(trace.events(), []);
        assert!(trace.is_truncated());
    }
}
