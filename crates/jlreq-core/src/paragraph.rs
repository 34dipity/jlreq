// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use alloc::{vec, vec::Vec};

use crate::axis::InlineExtent;
use crate::construct::{Construct, ConstructKind, is_math_token};
use crate::index::{BreakIndex, ClusterIndex, ConstructIndex, IndexVec, TypedIndex as _};
use crate::model::{InputError, InputErrorCode, ShapedText, WritingMode};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConstructLookup {
    parents: IndexVec<ConstructIndex, Option<ConstructIndex>>,
    innermost: IndexVec<ClusterIndex, Option<ConstructIndex>>,
    starts: Vec<ClusterIndex>,
    by_start: IndexVec<ConstructIndex, ConstructIndex>,
}

fn discard_closed<T>(stack: &mut Vec<T>, closed: impl Fn(&T) -> bool) {
    let depth = stack
        .iter()
        .rposition(|entry| !closed(entry))
        .and_then(|index| index.checked_add(1))
        .unwrap_or_default();
    stack.truncate(depth);
}

impl ConstructLookup {
    fn new(text: &ShapedText, constructs: &[Construct]) -> Self {
        if constructs.is_empty() {
            return Self {
                parents: IndexVec::empty(),
                innermost: IndexVec::empty(),
                starts: Vec::new(),
                by_start: IndexVec::empty(),
            };
        }
        let indexed = IndexVec::<ConstructIndex, _>::from_vec(constructs.iter().collect());
        let mut ranges: Vec<_> = indexed
            .iter_enumerated()
            .filter_map(|(ordinal, construct)| {
                let range = construct.range();
                Some((
                    ClusterIndex::new(text.cluster_ordinal(range.start)?),
                    ClusterIndex::new(text.cluster_ordinal(range.end)?),
                    ordinal,
                ))
            })
            .collect();
        ranges.sort_by(|left, right| {
            left.0
                .cmp(&right.0)
                .then_with(|| right.1.cmp(&left.1))
                .then_with(|| left.2.cmp(&right.2))
        });

        let mut ends = IndexVec::from_vec(vec![ClusterIndex::new(0); constructs.len()]);
        for &(_, end, ordinal) in &ranges {
            if let Some(value) = ends.get_mut(ordinal) {
                *value = end;
            }
        }
        let mut parents = IndexVec::from_vec(vec![None; constructs.len()]);
        let mut stack = Vec::new();
        for &(start, _, ordinal) in &ranges {
            discard_closed(&mut stack, |parent| {
                ends.get(*parent).is_none_or(|end| *end <= start)
            });
            if let Some(parent) = stack.last().copied() {
                if let Some(slot) = parents.get_mut(ordinal) {
                    *slot = Some(parent);
                }
            }
            stack.push(ordinal);
        }

        let mut innermost = IndexVec::from_vec(vec![None; text.clusters().len()]);
        stack.clear();
        let mut starting = ranges.iter().peekable();
        for cluster in 0..innermost.len() {
            let cluster = ClusterIndex::new(cluster);
            discard_closed(&mut stack, |active| {
                ends.get(*active).is_none_or(|end| *end <= cluster)
            });
            while let Some(range) = starting.next_if(|range| range.0 == cluster) {
                stack.push(range.2);
            }
            if let Some(slot) = innermost.get_mut(cluster) {
                *slot = stack.last().copied();
            }
        }
        let starts = ranges.iter().map(|range| range.0).collect();
        let by_start = IndexVec::from_vec(ranges.iter().map(|range| range.2).collect());
        Self {
            parents,
            innermost,
            starts,
            by_start,
        }
    }
}

/// The semantic kind of a caller-supplied line-break opportunity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum BreakKind {
    Allowed,
    Mandatory,
    Discretionary,
}

/// One break opportunity at a UTF-8 byte offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Break {
    offset: usize,
    kind: BreakKind,
}

impl Break {
    /// Declare an ordinary UAX #14 break opportunity.
    #[must_use]
    pub const fn allowed(offset: usize) -> Self {
        Self {
            offset,
            kind: BreakKind::Allowed,
        }
    }

    /// Declare a mandatory break.
    #[must_use]
    pub const fn mandatory(offset: usize) -> Self {
        Self {
            offset,
            kind: BreakKind::Mandatory,
        }
    }

    /// Declare a discretionary break that is penalized when taken.
    #[must_use]
    pub const fn discretionary(offset: usize) -> Self {
        Self {
            offset,
            kind: BreakKind::Discretionary,
        }
    }

    /// The UTF-8 byte offset immediately after the preceding cluster.
    #[must_use]
    pub const fn offset(self) -> usize {
        self.offset
    }

    /// Whether the paragraph must break here.
    #[must_use]
    pub const fn is_mandatory(self) -> bool {
        matches!(self.kind, BreakKind::Mandatory)
    }

    /// Whether choosing this opportunity carries a discretionary penalty.
    #[must_use]
    pub const fn is_discretionary(self) -> bool {
        matches!(self.kind, BreakKind::Discretionary)
    }
}

/// Inline alignment inside each line measure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Alignment {
    /// Align at inline start.
    Start,
    /// Center the line.
    Center,
    /// Align at inline end.
    End,
    /// Expand legal internal spacing to fill non-final lines.
    Justify,
}

impl Alignment {
    /// Every alignment.
    pub const ALL: [Self; 4] = {
        match Self::Start {
            Self::Start | Self::Center | Self::End | Self::Justify => {},
        }
        [Self::Start, Self::Center, Self::End, Self::Justify]
    };
}

/// Widow control for the final line (JLReq 3.5.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Widow {
    /// Do not impose a final-line cluster minimum.
    Allow,
    /// Prefer at least this many base clusters on the final line.
    MinimumClusters(u16),
}

/// Direction-independent alignment at a tab stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TabAlignment {
    /// Put the following segment's inline start at the stop.
    Start,
    /// Center the following segment on the stop.
    Center,
    /// Put the following segment's inline end at the stop.
    End,
    /// Align the start of the first shaped cluster containing this character with the stop.
    /// Align the field's inline end when the character is absent.
    Character(char),
}

/// One tab position measured from the line's inline start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TabStop {
    position: InlineExtent,
    alignment: TabAlignment,
}

impl TabStop {
    /// Build a positive tab position in caller units.
    ///
    /// # Errors
    ///
    /// [`InputErrorCode::InvalidTabStop`] when `position` is not positive.
    pub const fn new(position: InlineExtent, alignment: TabAlignment) -> Result<Self, InputError> {
        if !position.is_positive() {
            return Err(InputError::new(
                InputErrorCode::InvalidTabStop,
                None,
                "tab stops must have positive positions",
            ));
        }
        Ok(Self {
            position,
            alignment,
        })
    }

    /// The position from inline start in caller units.
    #[must_use]
    pub const fn position(self) -> InlineExtent {
        self.position
    }

    pub(crate) const fn position_units(self) -> i32 {
        self.position.units()
    }

    /// The direction-independent alignment.
    #[must_use]
    pub const fn alignment(self) -> TabAlignment {
        self.alignment
    }
}

/// A completely validated paragraph ready for exact, resource-bounded composition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paragraph {
    pub(crate) text: ShapedText,
    pub(crate) line_extent: InlineExtent,
    pub(crate) breaks: IndexVec<BreakIndex, Break>,
    pub(crate) constructs: Vec<Construct>,
    pub(crate) construct_index: ConstructLookup,
    pub(crate) tab_stops: Vec<TabStop>,
    pub(crate) line_tabs: Vec<bool>,
    pub(crate) first_line_indent: InlineExtent,
    pub(crate) alignment: Alignment,
    pub(crate) widow: Widow,
    pub(crate) writing_mode: WritingMode,
    pub(crate) on_grid: bool,
}

impl Paragraph {
    /// Start a builder around already-validated shaped text and a line measure.
    #[must_use]
    pub const fn builder(text: ShapedText, line_extent: InlineExtent) -> ParagraphBuilder {
        ParagraphBuilder {
            text,
            line_extent,
            breaks: Vec::new(),
            automatic_breaks: Vec::new(),
            constructs: Vec::new(),
            tab_stops: Vec::new(),
            first_line_indent: InlineExtent::zero(),
            alignment: Alignment::Justify,
            widow: Widow::Allow,
            writing_mode: WritingMode::HorizontalTb,
        }
    }

    /// The shaped source.
    #[must_use]
    pub const fn text(&self) -> &ShapedText {
        &self.text
    }

    /// The available inline extent per line.
    #[must_use]
    pub const fn line_extent(&self) -> InlineExtent {
        self.line_extent
    }

    pub(crate) const fn line_extent_units(&self) -> i32 {
        self.line_extent.units()
    }

    /// Validated break opportunities, including the implicit paragraph end.
    #[must_use]
    pub fn breaks(&self) -> &[Break] {
        self.breaks.as_slice()
    }

    /// Validated inline structures in declaration order.
    #[must_use]
    pub fn constructs(&self) -> &[Construct] {
        &self.constructs
    }

    pub(crate) fn find_construct_containing(
        &self,
        cluster: usize,
        mut matches: impl FnMut(&Construct) -> bool,
    ) -> Option<(usize, &Construct)> {
        let mut current = self
            .construct_index
            .innermost
            .get(ClusterIndex::new(cluster))
            .copied()
            .flatten();
        let mut selected: Option<ConstructIndex> = None;
        while let Some(ordinal) = current {
            if self.constructs.get(ordinal.get()).is_some_and(&mut matches) {
                selected = Some(selected.map_or(ordinal, |previous| previous.min(ordinal)));
            }
            current = self.construct_index.parents.get(ordinal).copied().flatten();
        }
        selected.and_then(|ordinal| {
            self.constructs
                .get(ordinal.get())
                .map(|construct| (ordinal.get(), construct))
        })
    }

    pub(crate) fn visit_constructs_containing(
        &self,
        cluster: usize,
        mut visit: impl FnMut(usize, &Construct),
    ) {
        let mut current = self
            .construct_index
            .innermost
            .get(ClusterIndex::new(cluster))
            .copied()
            .flatten();
        while let Some(ordinal) = current {
            if let Some(construct) = self.constructs.get(ordinal.get()) {
                visit(ordinal.get(), construct);
            }
            current = self.construct_index.parents.get(ordinal).copied().flatten();
        }
    }

    pub(crate) fn visit_constructs_overlapping(
        &self,
        start: usize,
        end: usize,
        mut visit: impl FnMut(usize, &Construct),
    ) {
        if start >= end {
            return;
        }
        self.visit_constructs_containing(start, &mut visit);
        let first = self
            .construct_index
            .starts
            .partition_point(|construct_start| construct_start.get() <= start);
        let last = self
            .construct_index
            .starts
            .partition_point(|construct_start| construct_start.get() < end);
        let range = ConstructIndex::new(first)..ConstructIndex::new(last);
        if let Some(ordinals) = self.construct_index.by_start.range_of(range) {
            for ordinal in ordinals {
                if let Some(construct) = self.constructs.get(ordinal.get()) {
                    visit(ordinal.get(), construct);
                }
            }
        }
    }

    pub(crate) fn collect_constructs_overlapping(
        &self,
        start: usize,
        end: usize,
        ordinals: &mut Vec<usize>,
    ) {
        ordinals.clear();
        self.visit_constructs_overlapping(start, end, |ordinal, _| ordinals.push(ordinal));
        ordinals.sort_unstable();
    }

    /// Validated, increasing tab stops.
    #[must_use]
    pub fn tab_stops(&self) -> &[TabStop] {
        &self.tab_stops
    }

    /// The first-line indent in caller units.
    #[must_use]
    pub const fn first_line_indent(&self) -> InlineExtent {
        self.first_line_indent
    }

    /// The line alignment.
    #[must_use]
    pub const fn alignment(&self) -> Alignment {
        self.alignment
    }

    /// The final-line widow preference.
    #[must_use]
    pub const fn widow(&self) -> Widow {
        self.widow
    }

    /// The paragraph writing mode.
    #[must_use]
    pub const fn writing_mode(&self) -> WritingMode {
        self.writing_mode
    }
}

/// Collects and jointly validates paragraph-level inputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParagraphBuilder {
    text: ShapedText,
    line_extent: InlineExtent,
    breaks: Vec<Break>,
    automatic_breaks: Vec<usize>,
    constructs: Vec<Construct>,
    tab_stops: Vec<TabStop>,
    first_line_indent: InlineExtent,
    alignment: Alignment,
    widow: Widow,
    writing_mode: WritingMode,
}

impl ParagraphBuilder {
    /// Add break opportunities, replacing none already added.
    #[must_use]
    pub fn breaks<I>(mut self, breaks: I) -> Self
    where
        I: IntoIterator<Item = Break>,
    {
        self.breaks.extend(breaks);
        self
    }

    /// Offer automatic cluster-boundary candidates, filtered by the inline structures.
    ///
    /// Explicit breaks take precedence, and automatic candidates never split warichu or introduce furiwake sublines.
    /// Invalid shaped-cluster boundaries remain input errors.
    #[must_use]
    pub fn automatic_breaks<I>(mut self, offsets: I) -> Self
    where
        I: IntoIterator<Item = usize>,
    {
        self.automatic_breaks.extend(offsets);
        self
    }

    /// Add inline structures.
    #[must_use]
    pub fn constructs<I>(mut self, constructs: I) -> Self
    where
        I: IntoIterator<Item = Construct>,
    {
        self.constructs.extend(constructs);
        self
    }

    /// Add paragraph tab stops.
    #[must_use]
    pub fn tab_stops<I>(mut self, stops: I) -> Self
    where
        I: IntoIterator<Item = TabStop>,
    {
        self.tab_stops.extend(stops);
        self
    }

    /// Set a non-negative first-line indent.
    #[must_use]
    pub const fn first_line_indent(mut self, indent: InlineExtent) -> Self {
        self.first_line_indent = indent;
        self
    }

    /// Set line alignment.
    #[must_use]
    pub const fn alignment(mut self, alignment: Alignment) -> Self {
        self.alignment = alignment;
        self
    }

    /// Set final-line widow control.
    #[must_use]
    pub const fn widow(mut self, widow: Widow) -> Self {
        self.widow = widow;
        self
    }

    /// Set logical-to-physical writing mode.
    #[must_use]
    pub const fn writing_mode(mut self, writing_mode: WritingMode) -> Self {
        self.writing_mode = writing_mode;
        self
    }

    /// Validate all cross-input invariants.
    ///
    /// # Errors
    ///
    /// [`InputErrorCode::InvalidLineExtent`] when the line extent is not positive.
    /// [`InputErrorCode::InvalidIndent`] when the indent is negative or reaches the line extent.
    /// The construct, break, and tab-stop validations return their own [`InputErrorCode`] codes.
    pub fn build(mut self) -> Result<Paragraph, InputError> {
        if !self.line_extent.is_positive() {
            return Err(InputError::new(
                InputErrorCode::InvalidLineExtent,
                None,
                "line extent must be positive",
            ));
        }
        if self.first_line_indent.is_negative() || self.first_line_indent >= self.line_extent {
            return Err(InputError::new(
                InputErrorCode::InvalidIndent,
                None,
                "first-line indent must be non-negative and smaller than the line extent",
            ));
        }

        validate_constructs(&self.text, &self.constructs)?;
        let line_tabs = line_tab_mask(&self.text, &self.constructs, self.writing_mode);
        let blocked = blocked_break_boundaries(&self.text, &self.constructs);
        let stated_breaks = validate_breaks(&self.text, &blocked, &line_tabs, &mut self.breaks)?;
        validate_construct_breaks(&self.text, &self.constructs, &stated_breaks)?;
        self.add_automatic_breaks(&blocked)?;
        validate_tab_stops(self.line_extent, &mut self.tab_stops)?;
        validate_tabs(&self.text, &self.breaks, &line_tabs, &self.tab_stops)?;
        refuse_breaks_inside_constructs(&self.text, &blocked, &self.breaks)?;

        let construct_index = ConstructLookup::new(&self.text, &self.constructs);
        Ok(Paragraph {
            text: self.text,
            line_extent: self.line_extent,
            breaks: IndexVec::from_vec(self.breaks),
            constructs: self.constructs,
            construct_index,
            tab_stops: self.tab_stops,
            line_tabs,
            first_line_indent: self.first_line_indent,
            alignment: self.alignment,
            widow: self.widow,
            writing_mode: self.writing_mode,
            on_grid: false,
        })
    }

    fn add_automatic_breaks(&mut self, blocked: &[bool]) -> Result<(), InputError> {
        if self.automatic_breaks.is_empty() {
            return Ok(());
        }
        let declared_splits = boundaries_strictly_inside(
            self.text.clusters().len(),
            self.constructs
                .iter()
                .filter(|construct| stacks_text_off_the_line(construct, self.writing_mode))
                .filter_map(|construct| cluster_span(&self.text, &construct.range()))
                .collect(),
        );
        let mut accepted = Vec::new();
        for &offset in &self.automatic_breaks {
            validate_break_offset(&self.text, offset)?;
            let ordinal = self.text.cluster_ordinal(offset);
            if automatic_boundary_allowed(
                offset,
                BoundaryRule::at(blocked, ordinal),
                BoundaryRule::at(&declared_splits, ordinal),
            ) {
                accepted.push(offset);
            }
        }
        merge_automatic_breaks(&mut self.breaks, accepted);
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BoundaryRule {
    Missing,
    Blocked,
    Open,
}

impl BoundaryRule {
    fn at(mask: &[bool], ordinal: Option<usize>) -> Self {
        match ordinal.and_then(|index| mask.get(index)) {
            None => Self::Missing,
            Some(true) => Self::Blocked,
            Some(false) => Self::Open,
        }
    }
}

fn automatic_boundary_allowed(
    offset: usize,
    blocked: BoundaryRule,
    declared_split: BoundaryRule,
) -> bool {
    offset != 0 && blocked == BoundaryRule::Open && declared_split == BoundaryRule::Open
}

fn merge_automatic_breaks(breaks: &mut Vec<Break>, automatic: Vec<usize>) {
    breaks.extend(automatic.into_iter().map(Break::allowed));
    breaks.sort_by_key(|opportunity| opportunity.offset);
    breaks.dedup_by_key(|opportunity| opportunity.offset);
}

fn validate_constructs(text: &ShapedText, constructs: &[Construct]) -> Result<(), InputError> {
    for construct in constructs {
        validate_construct(text, construct)?;
    }
    validate_construct_nesting(constructs)
}

fn validate_construct(text: &ShapedText, construct: &Construct) -> Result<(), InputError> {
    let range = construct.range();
    if range.start >= range.end || range.end > text.source().len() {
        return Err(InputError::new(
            InputErrorCode::ConstructOutOfRange,
            Some(range),
            "a construct is empty or outside the paragraph source",
        ));
    }
    if !text.cluster_boundary(range.start) || !text.cluster_boundary(range.end) {
        return Err(InputError::new(
            InputErrorCode::ConstructSplitsCluster,
            Some(range),
            "construct endpoints must be shaped-cluster boundaries",
        ));
    }
    if let ConstructKind::Ruby(ruby) = construct.structure() {
        for run in ruby.runs() {
            if !text.cluster_boundary(run.base().start) || !text.cluster_boundary(run.base().end) {
                return Err(InputError::new(
                    InputErrorCode::RubyRunSplitsCluster,
                    Some(run.base()),
                    "ruby base runs must end at shaped-cluster boundaries",
                ));
            }
            if ruby.kind() == crate::RubyKind::Mono
                && cluster_span(text, &run.base()).and_then(|(start, end)| end.checked_sub(start))
                    != Some(1)
            {
                return Err(InputError::new(
                    InputErrorCode::MonoRubyRunShape,
                    Some(run.base()),
                    "each mono-ruby run must cover exactly one shaped base cluster",
                ));
            }
        }
    }
    match construct.structure() {
        ConstructKind::Furiwake { columns, .. } if *columns == 0 => {
            return Err(InputError::new(
                InputErrorCode::InvalidFuriwakeColumns,
                Some(range),
                "furiwake needs at least one column",
            ));
        },
        ConstructKind::Furiwake { line_gap, .. } if line_gap.is_negative() => {
            return Err(InputError::new(
                InputErrorCode::InvalidFuriwakeLineGap,
                Some(range),
                "furiwake line gap must not be negative",
            ));
        },
        ConstructKind::Jidori { cells, .. } if *cells == 0 => {
            return Err(InputError::new(
                InputErrorCode::InvalidJidoriCells,
                Some(range),
                "jidori needs at least one cell",
            ));
        },
        ConstructKind::Ruby(_)
        | ConstructKind::TateChuYoko(_)
        | ConstructKind::Emphasis { .. }
        | ConstructKind::Warichu(_)
        | ConstructKind::Furiwake { .. }
        | ConstructKind::Jidori { .. }
        | ConstructKind::ReferenceMark { .. }
        | ConstructKind::Script { .. }
        | ConstructKind::Formula(_) => {},
    }
    Ok(())
}

fn validate_construct_nesting(constructs: &[Construct]) -> Result<(), InputError> {
    let mut ordered: Vec<_> = constructs.iter().map(Construct::range).collect();
    ordered.sort_by(|left, right| {
        left.start
            .cmp(&right.start)
            .then_with(|| right.end.cmp(&left.end))
    });
    let mut stack = Vec::new();
    for current in ordered {
        discard_closed(&mut stack, |open: &core::ops::Range<usize>| {
            open.end <= current.start
        });
        if let Some(open) = stack.last() {
            if current.end > open.end {
                return Err(InputError::new(
                    InputErrorCode::CrossingConstructs,
                    Some(open.start.min(current.start)..open.end.max(current.end)),
                    "inline construct ranges may nest or be disjoint, but may not cross",
                ));
            }
        }
        stack.push(current);
    }
    Ok(())
}

/// Whether `construct` sets its text somewhere other than along the line, so that the line holds it at one position however many characters it holds.
///
/// A tate-chu-yoko run runs across the line and a warichu's and a furiwake's sublines run beside it; a tate-chu-yoko construct in horizontal composition sets its text along the line like any other text, which is what the rest of this engine reads it as (`docs/decisions/tab-line-correspondence.md`).
pub(crate) fn stacks_text_off_the_line(construct: &Construct, writing_mode: WritingMode) -> bool {
    match construct.structure() {
        ConstructKind::TateChuYoko(_) => writing_mode == WritingMode::VerticalRl,
        ConstructKind::Warichu(_) | ConstructKind::Furiwake { .. } => true,
        ConstructKind::Ruby(_)
        | ConstructKind::Emphasis { .. }
        | ConstructKind::Jidori { .. }
        | ConstructKind::ReferenceMark { .. }
        | ConstructKind::Script { .. }
        | ConstructKind::Formula(_) => false,
    }
}

fn validate_breaks(
    text: &ShapedText,
    blocked: &[bool],
    line_tabs: &[bool],
    breaks: &mut Vec<Break>,
) -> Result<Vec<Break>, InputError> {
    let end = text.source().len();
    for opportunity in &*breaks {
        validate_break_offset(text, opportunity.offset)?;
    }
    breaks.retain(|opportunity| opportunity.offset != 0);
    breaks.sort_by_key(|opportunity| opportunity.offset);
    if breaks
        .windows(2)
        .any(|pair| matches!(pair, [before, after] if before.offset == after.offset))
    {
        return Err(InputError::new(
            InputErrorCode::DuplicateBreak,
            None,
            "each byte offset may carry only one break kind",
        ));
    }
    let stated = breaks.clone();
    let mut generated_tab_breaks = Vec::new();
    for (ordinal, cluster) in text.clusters().iter().enumerate() {
        if !line_tabs.get(ordinal).copied().unwrap_or(false) {
            continue;
        }
        let offset = cluster.range().start;
        if offset != 0
            && !blocked.get(ordinal).copied().unwrap_or(false)
            && breaks
                .binary_search_by_key(&offset, |opportunity| opportunity.offset)
                .is_err()
        {
            generated_tab_breaks.push(Break::allowed(offset));
        }
    }
    breaks.extend(generated_tab_breaks);
    breaks.sort_by_key(|opportunity| opportunity.offset);
    if breaks.last().is_none_or(|last| last.offset != end) {
        breaks.push(Break::mandatory(end));
    } else if let Some(last) = breaks.last_mut() {
        last.kind = BreakKind::Mandatory;
    }
    Ok(stated)
}

fn validate_break_offset(text: &ShapedText, offset: usize) -> Result<(), InputError> {
    if offset > text.source().len() || !text.cluster_boundary(offset) {
        return Err(InputError::new(
            InputErrorCode::BreakSplitsCluster,
            Some(offset..offset),
            "break offsets must be shaped-cluster boundaries",
        ));
    }
    Ok(())
}

fn refuse_breaks_inside_constructs(
    text: &ShapedText,
    blocked: &[bool],
    breaks: &[Break],
) -> Result<(), InputError> {
    let refused = breaks.iter().find(|opportunity| {
        text.cluster_ordinal(opportunity.offset)
            .and_then(|boundary| blocked.get(boundary))
            .copied()
            .unwrap_or(false)
    });
    refused.map_or(Ok(()), |opportunity| {
        Err(InputError::new(
            InputErrorCode::BreakInsideConstruct,
            Some(opportunity.offset..opportunity.offset),
            "this inline structure is indivisible at the requested break",
        ))
    })
}

fn blocked_break_boundaries(text: &ShapedText, constructs: &[Construct]) -> Vec<bool> {
    let mut indivisible = Vec::new();
    let mut formulae = Vec::new();
    for construct in constructs {
        match construct.structure() {
            ConstructKind::TateChuYoko(range)
            | ConstructKind::Jidori { range, .. }
            | ConstructKind::ReferenceMark { range, .. }
            | ConstructKind::Script { range, .. } => {
                indivisible.extend(cluster_span(text, range));
            },
            ConstructKind::Ruby(ruby) => indivisible.extend(
                ruby.runs()
                    .iter()
                    .filter_map(|run| cluster_span(text, &run.base())),
            ),
            ConstructKind::Formula(range) => formulae.extend(cluster_span(text, range)),
            ConstructKind::Emphasis { .. }
            | ConstructKind::Warichu(_)
            | ConstructKind::Furiwake { .. } => {},
        }
    }
    let boundary_count = text.clusters().len();
    let inside_indivisible = boundaries_strictly_inside(boundary_count, indivisible);
    let inside_formula = boundaries_strictly_inside(boundary_count, formulae);
    inside_indivisible
        .iter()
        .zip(&inside_formula)
        .enumerate()
        .map(|(boundary, (&held, &in_formula))| {
            held || (in_formula && !boundary_touches_math_token(text, boundary))
        })
        .collect()
}

fn cluster_span(text: &ShapedText, range: &core::ops::Range<usize>) -> Option<(usize, usize)> {
    Some((
        text.cluster_ordinal(range.start)?,
        text.cluster_ordinal(range.end)?,
    ))
}

fn boundaries_strictly_inside(boundary_count: usize, mut spans: Vec<(usize, usize)>) -> Vec<bool> {
    spans.sort_unstable();
    let mut inside = vec![false; boundary_count];
    let mut reached = 0_usize;
    for (start, end) in spans {
        let first = start.max(reached);
        for boundary in (first..end).skip(usize::from(first == start)) {
            if let Some(flag) = inside.get_mut(boundary) {
                *flag = true;
            }
        }
        reached = reached.max(end);
    }
    inside
}

fn boundary_touches_math_token(text: &ShapedText, boundary: usize) -> bool {
    boundary
        .checked_sub(1)
        .and_then(|ordinal| text.clusters().get(ordinal))
        .and_then(|cluster| single_cluster_character(text, cluster))
        .is_some_and(is_math_token)
        || text
            .clusters()
            .get(boundary)
            .and_then(|cluster| single_cluster_character(text, cluster))
            .is_some_and(is_math_token)
}

fn validate_construct_breaks(
    text: &ShapedText,
    constructs: &[Construct],
    breaks: &[Break],
) -> Result<(), InputError> {
    for construct in constructs {
        let ConstructKind::Furiwake { range, columns, .. } = construct.structure() else {
            continue;
        };
        let cluster_count =
            cluster_span(text, range).and_then(|(start, end)| end.checked_sub(start));
        if cluster_count.is_none_or(|count| usize::from(*columns) > count) {
            return Err(InputError::new(
                InputErrorCode::FuriwakeEmptySubline,
                Some(range.clone()),
                "every furiwake subline must contain at least one shaped cluster",
            ));
        }
        let first_split = breaks.partition_point(|opportunity| opportunity.offset <= range.start);
        let after_last_split = breaks.partition_point(|opportunity| opportunity.offset < range.end);
        let sublines = after_last_split
            .checked_sub(first_split)
            .and_then(|splits| splits.checked_add(1));
        if sublines != Some(usize::from(*columns)) {
            return Err(InputError::new(
                InputErrorCode::FuriwakeSplitCount,
                Some(range.clone()),
                "furiwake needs exactly one declared split between adjacent sublines",
            ));
        }
    }
    Ok(())
}

fn single_cluster_character(text: &ShapedText, cluster: &crate::Cluster) -> Option<char> {
    let mut characters = text.source().get(cluster.range())?.chars();
    let character = characters.next()?;
    characters.next().is_none().then_some(character)
}

fn validate_tab_stops(line_extent: InlineExtent, stops: &mut [TabStop]) -> Result<(), InputError> {
    stops.sort_by_key(|stop| stop.position);
    for stop in &*stops {
        if stop.position >= line_extent {
            return Err(InputError::new(
                InputErrorCode::TabStopOutsideLine,
                None,
                "tab stops must be inside the line extent",
            ));
        }
    }
    if stops
        .windows(2)
        .any(|pair| matches!(pair, [before,after] if before.position == after.position))
    {
        return Err(InputError::new(
            InputErrorCode::DuplicateTabStop,
            None,
            "tab stop positions must be unique",
        ));
    }
    Ok(())
}

fn validate_tabs(
    text: &ShapedText,
    breaks: &[Break],
    line_tabs: &[bool],
    stops: &[TabStop],
) -> Result<(), InputError> {
    let mut available = stops.iter();
    let mut mandatory = breaks
        .iter()
        .filter(|opportunity| opportunity.is_mandatory())
        .peekable();
    for (ordinal, cluster) in text.clusters().iter().enumerate() {
        if line_tabs.get(ordinal).copied().unwrap_or(false) && available.next().is_none() {
            return Err(InputError::new(
                InputErrorCode::InsufficientTabStops,
                Some(cluster.range()),
                "each tab character needs a declared stop on its mandatory-delimited line",
            ));
        }
        if mandatory
            .next_if(|opportunity| opportunity.offset() == cluster.range().end)
            .is_some()
        {
            available = stops.iter();
        }
    }
    Ok(())
}

fn line_tab_mask(
    text: &ShapedText,
    constructs: &[Construct],
    writing_mode: WritingMode,
) -> Vec<bool> {
    let mut ends = vec![0_usize; text.clusters().len()];
    for construct in constructs {
        if !stacks_text_off_the_line(construct, writing_mode) {
            continue;
        }
        if let Some((start, end)) = cluster_span(text, &construct.range()) {
            if let Some(last) = ends.get_mut(start) {
                *last = (*last).max(end);
            }
        }
    }
    text.clusters()
        .iter()
        .zip(outside_lanes(&ends))
        .map(|(cluster, outside)| outside && text.source().get(cluster.range()) == Some("\t"))
        .collect()
}

/// A tab consumes a line stop once all lanes that started at or before its cluster have ended.
fn outside_lanes(ends: &[usize]) -> impl Iterator<Item = bool> {
    let mut reached = 0_usize;
    ends.iter().enumerate().map(move |(ordinal, &end)| {
        reached = reached.max(end);
        ordinal >= reached
    })
}

#[cfg(kani)]
mod kani_laws;

#[cfg(test)]
mod tests {
    use alloc::{vec, vec::Vec};

    use super::{
        Alignment, Break, Construct, ConstructKind, InputErrorCode, Paragraph, ShapedText,
        TabAlignment, TabStop, Widow, WritingMode, blocked_break_boundaries, validate_breaks,
        validate_tabs,
    };
    use crate::axis::InlineExtent;
    use crate::construct::{Ruby, RubyKind, RubyRun};
    use crate::model::{Cluster, Frame, Size};

    fn text(source: &str) -> ShapedText {
        let mut scalars = source.char_indices();
        let clusters = core::iter::from_fn(|| {
            let (start, _) = scalars.next()?;
            Some(Cluster::new(
                start..scalars.offset(),
                InlineExtent::from_units(500),
            ))
        });
        ShapedText::new(
            source,
            Size::square(1_000).expect("positive size"),
            Frame::FullEm,
            clusters,
        )
        .expect("valid shaped text")
    }

    fn proportional_one_cluster(source: &str) -> ShapedText {
        ShapedText::new(
            source,
            Size::square(1_000).expect("positive size"),
            Frame::Proportional,
            [Cluster::new(0..source.len(), InlineExtent::from_units(500))],
        )
        .expect("valid proportional cluster")
    }

    #[test]
    fn break_and_paragraph_accessors_preserve_declared_values() {
        let allowed = Break::allowed(1);
        let mandatory = Break::mandatory(2);
        let discretionary = Break::discretionary(3);
        assert_eq!(allowed.offset(), 1);
        assert!(!allowed.is_mandatory());
        assert!(!allowed.is_discretionary());
        assert_eq!(mandatory.offset(), 2);
        assert!(mandatory.is_mandatory());
        assert!(!mandatory.is_discretionary());
        assert_eq!(discretionary.offset(), 3);
        assert!(!discretionary.is_mandatory());
        assert!(discretionary.is_discretionary());
    }

    #[test]
    fn paragraph_accessors_preserve_declared_values() {
        let paragraph = Paragraph::builder(text("ab"), InlineExtent::from_units(2_000))
            .breaks([Break::allowed(1)])
            .constructs([Construct::emphasis_dots(0..1, '・')])
            .tab_stops([
                TabStop::new(InlineExtent::from_units(700), TabAlignment::End).expect("valid stop"),
            ])
            .first_line_indent(InlineExtent::from_units(123))
            .alignment(Alignment::End)
            .widow(Widow::MinimumClusters(2))
            .writing_mode(WritingMode::VerticalRl)
            .build()
            .expect("valid paragraph");
        assert_eq!(paragraph.line_extent().units(), 2_000_i32);
        assert_eq!(paragraph.breaks().len(), 2);
        assert_eq!(paragraph.constructs().len(), 1);
        assert_eq!(paragraph.tab_stops().len(), 1);
        assert_eq!(paragraph.first_line_indent().units(), 123_i32);
        assert_eq!(paragraph.alignment(), Alignment::End);
        assert_eq!(paragraph.widow(), Widow::MinimumClusters(2));
        assert_eq!(paragraph.writing_mode(), WritingMode::VerticalRl);
    }

    #[test]
    fn indent_and_construct_range_guards_are_independent() {
        for indent in [-1_i32, 1_000_i32] {
            let error = Paragraph::builder(text("a"), InlineExtent::from_units(1_000))
                .first_line_indent(InlineExtent::from_units(indent))
                .build()
                .expect_err("invalid indent");
            assert_eq!(error.code(), InputErrorCode::InvalidIndent);
        }

        for construct in [
            Construct::emphasis_dots(0..0, '・'),
            Construct::emphasis_dots(0..2, '・'),
        ] {
            let error = Paragraph::builder(text("a"), InlineExtent::from_units(1_000))
                .constructs([construct])
                .build()
                .expect_err("invalid construct range");
            assert_eq!(error.code(), InputErrorCode::ConstructOutOfRange);
        }

        let error = Paragraph::builder(
            proportional_one_cluster("ab"),
            InlineExtent::from_units(1_000),
        )
        .constructs([Construct::emphasis_dots(0..1, '・')])
        .build()
        .expect_err("construct splits shaped cluster");
        assert_eq!(error.code(), InputErrorCode::ConstructSplitsCluster);
    }

    #[test]
    fn ruby_and_special_construct_guards_are_independent() {
        let annotation = text("xy");
        let split_run_ruby = Ruby::new(
            RubyKind::Jukugo,
            0..2,
            annotation,
            [RubyRun::new(0..1, 0..1), RubyRun::new(1..2, 1..2)],
        )
        .expect("document-level ruby runs");
        let error = Paragraph::builder(
            proportional_one_cluster("ab"),
            InlineExtent::from_units(1_000),
        )
        .constructs([Construct::ruby(split_run_ruby)])
        .build()
        .expect_err("ruby run splits the shaped base");
        assert_eq!(error.code(), InputErrorCode::RubyRunSplitsCluster);

        let mono = Ruby::new(RubyKind::Mono, 0..2, text("x"), [RubyRun::new(0..2, 0..1)])
            .expect("document-level mono ruby");
        let mono_error = Paragraph::builder(text("ab"), InlineExtent::from_units(1_000))
            .constructs([Construct::ruby(mono)])
            .build()
            .expect_err("mono run covers two clusters");
        assert_eq!(mono_error.code(), InputErrorCode::MonoRubyRunShape);

        let cases = [
            (
                Construct::furiwake(0..1, 0, crate::BlockExtent::zero()),
                InputErrorCode::InvalidFuriwakeColumns,
            ),
            (
                Construct::furiwake(0..1, 1, crate::BlockExtent::from_units(-1)),
                InputErrorCode::InvalidFuriwakeLineGap,
            ),
            (
                Construct::jidori(0..1, 0),
                InputErrorCode::InvalidJidoriCells,
            ),
        ];
        for (construct, code) in cases {
            let case_error = Paragraph::builder(text("a"), InlineExtent::from_units(1_000))
                .constructs([construct])
                .build()
                .expect_err("invalid special construct");
            assert_eq!(case_error.code(), code);
        }
    }

    #[test]
    fn construct_stack_accepts_adjacency_and_rejects_crossing() {
        let adjacent = Paragraph::builder(text("abc"), InlineExtent::from_units(1_000))
            .constructs([
                Construct::emphasis_dots(0..1, '・'),
                Construct::emphasis_dots(1..2, '・'),
            ])
            .build();
        adjacent.unwrap();

        let shared_end = Paragraph::builder(text("abc"), InlineExtent::from_units(1_000))
            .constructs([
                Construct::emphasis_dots(0..2, '・'),
                Construct::reference_mark(1..2, text("※")),
            ])
            .build();
        shared_end.unwrap();

        let crossing = Paragraph::builder(text("abc"), InlineExtent::from_units(1_000))
            .constructs([
                Construct::emphasis_dots(0..2, '・'),
                Construct::emphasis_dots(1..3, '・'),
            ])
            .build()
            .expect_err("crossing constructs");
        assert_eq!(crossing.code(), InputErrorCode::CrossingConstructs);

        let indexed = Paragraph::builder(text("abcde"), InlineExtent::from_units(5_000))
            .constructs([
                Construct::emphasis_dots(1..4, '・'),
                Construct::reference_mark(2..3, text("※")),
                Construct::script(4..5, text("x")),
            ])
            .build()
            .expect("nested and adjacent indexed constructs");
        let mut ordinals = Vec::new();
        indexed.collect_constructs_overlapping(2, 3, &mut ordinals);
        assert_eq!(ordinals, [0, 1]);
        indexed.collect_constructs_overlapping(3, 5, &mut ordinals);
        assert_eq!(ordinals, [0, 2]);
        indexed.collect_constructs_overlapping(0, 1, &mut ordinals);
        assert!(ordinals.is_empty(), "{ordinals:?}");

        let (first, _) = indexed
            .find_construct_containing(2, |_| true)
            .expect("both nested constructs contain the cluster");
        assert_eq!(first, 0);
        let (inner, _) = indexed
            .find_construct_containing(2, |construct| {
                matches!(construct.structure(), ConstructKind::ReferenceMark { .. })
            })
            .expect("the inner reference mark contains the cluster");
        assert_eq!(inner, 1);
        assert!(indexed.find_construct_containing(0, |_| true).is_none());
    }

    #[test]
    fn automatic_candidates_preserve_explicit_breaks_and_validate_offsets() {
        let paragraph = Paragraph::builder(text("abcd"), InlineExtent::from_units(1_000))
            .breaks([Break::discretionary(2), Break::mandatory(3)])
            .automatic_breaks([0, 1, 1, 2, 3, 4])
            .build()
            .expect("automatic duplicates are harmless");
        assert_eq!(
            paragraph.breaks(),
            [
                Break::allowed(1),
                Break::discretionary(2),
                Break::mandatory(3),
                Break::mandatory(4)
            ],
        );
        for offset in [1, 7, usize::MAX] {
            let error = Paragraph::builder(text("日本"), InlineExtent::from_units(1_000))
                .automatic_breaks([offset])
                .build()
                .expect_err("automatic offsets must be shaped boundaries");
            assert_eq!(error.code(), InputErrorCode::BreakSplitsCluster);
        }
    }

    #[test]
    fn automatic_candidates_share_nested_and_ruby_run_restrictions() {
        let ruby = Ruby::new(
            RubyKind::Jukugo,
            0..4,
            text("xy"),
            [RubyRun::new(0..2, 0..1), RubyRun::new(2..4, 1..2)],
        )
        .expect("valid runs");
        let paragraph = Paragraph::builder(text("abcd"), InlineExtent::from_units(1_000))
            .constructs([Construct::ruby(ruby), Construct::emphasis_dots(0..4, '.')])
            .automatic_breaks(0..=4)
            .build()
            .expect("ruby run boundaries remain candidates");
        assert_eq!(paragraph.breaks(), [Break::allowed(2), Break::mandatory(4)]);

        let nested = [
            Construct::emphasis_dots(0..4, '.'),
            Construct::tate_chu_yoko(1..3),
        ];
        let nested_paragraph = Paragraph::builder(text("abcd"), InlineExtent::from_units(1_000))
            .constructs(nested.clone())
            .automatic_breaks(0..=4)
            .build()
            .expect("automatic candidates skip the nested indivisible range");
        assert_eq!(
            nested_paragraph.breaks(),
            [Break::allowed(1), Break::allowed(3), Break::mandatory(4)]
        );
        let error = Paragraph::builder(text("abcd"), InlineExtent::from_units(1_000))
            .constructs(nested)
            .breaks([Break::allowed(2)])
            .automatic_breaks(0..=4)
            .build()
            .expect_err("explicit illegal breaks must still fail");
        assert_eq!(error.code(), InputErrorCode::BreakInsideConstruct);
    }

    #[test]
    fn automatic_formula_candidates_touch_math_tokens() {
        let paragraph = Paragraph::builder(text("ab+cd"), InlineExtent::from_units(1_000))
            .constructs([Construct::formula(0..5)])
            .automatic_breaks(0..=5)
            .build()
            .expect("formula candidates use the same token rules");
        assert_eq!(
            paragraph.breaks(),
            [Break::allowed(2), Break::allowed(3), Break::mandatory(5)]
        );
    }

    #[test]
    fn automatic_candidates_do_not_create_furiwake_sublines() {
        let construct = Construct::furiwake(0..6, 2, crate::BlockExtent::zero());
        let paragraph = Paragraph::builder(text("abcdef"), InlineExtent::from_units(1_000))
            .constructs([construct.clone()])
            .breaks([Break::mandatory(3)])
            .automatic_breaks(0..=6)
            .build()
            .expect("only the declared lane split survives");
        assert_eq!(
            paragraph.breaks(),
            [Break::mandatory(3), Break::mandatory(6)]
        );
        let error = Paragraph::builder(text("abcdef"), InlineExtent::from_units(1_000))
            .constructs([construct])
            .automatic_breaks([3])
            .build()
            .expect_err("automatic candidates cannot satisfy a declared split");
        assert_eq!(error.code(), InputErrorCode::FuriwakeSplitCount);
    }

    #[test]
    fn automatic_candidates_keep_group_ruby_and_undeclared_warichu_whole() {
        let ruby = Ruby::new(
            RubyKind::Group,
            0..4,
            text("xy"),
            [RubyRun::new(0..4, 0..2)],
        )
        .expect("valid group ruby");
        for construct in [
            Construct::ruby(ruby),
            Construct::tate_chu_yoko(0..4),
            Construct::warichu(0..4),
        ] {
            let paragraph = Paragraph::builder(text("abcd"), InlineExtent::from_units(1_000))
                .constructs([construct])
                .automatic_breaks(0..=4)
                .build()
                .expect("indivisible automatic candidates are discarded");
            assert_eq!(paragraph.breaks(), [Break::mandatory(4)]);
        }
        let paragraph = Paragraph::builder(text("abcd"), InlineExtent::from_units(1_000))
            .constructs([Construct::warichu(0..4)])
            .breaks([Break::discretionary(2)])
            .automatic_breaks(0..=4)
            .build()
            .expect("explicit warichu splits are preserved");
        assert_eq!(
            paragraph.breaks(),
            [Break::discretionary(2), Break::mandatory(4)]
        );
    }

    #[test]
    fn generated_tab_breaks_respect_start_blocking_and_existing_offsets() {
        let tab_text = text("\tab");
        let mut tab_breaks = vec![Break::allowed(1)];
        let line_tabs = vec![true, true, false];
        let caller_breaks =
            validate_breaks(&tab_text, &[], &line_tabs, &mut tab_breaks).expect("valid tab breaks");
        assert_eq!(caller_breaks, [Break::allowed(1)]);
        assert_eq!(
            tab_breaks
                .iter()
                .map(|opportunity| opportunity.offset())
                .collect::<Vec<_>>(),
            vec![1, 3]
        );

        let blocked_text = text("a\tb");
        let blocked = blocked_break_boundaries(&blocked_text, &[Construct::tate_chu_yoko(0..3)]);
        let mut generated_breaks = Vec::new();
        let blocked_caller_breaks = validate_breaks(
            &blocked_text,
            &blocked,
            &[false, true, false],
            &mut generated_breaks,
        )
        .expect("blocked tab boundary is not generated");
        assert_eq!(blocked_caller_breaks, []);
        assert_eq!(
            generated_breaks
                .iter()
                .map(|opportunity| opportunity.offset())
                .collect::<Vec<_>>(),
            vec![3]
        );
    }

    #[test]
    fn mandatory_break_resets_tab_stop_consumption() {
        let shaped = text("\tA\t");
        let stops = vec![
            TabStop::new(InlineExtent::from_units(500), TabAlignment::Start).expect("valid stop"),
        ];
        validate_tabs(
            &shaped,
            &[Break::mandatory(2), Break::mandatory(3)],
            &[true, false, true],
            &stops,
        )
        .expect("one stop is reusable after a mandatory break");

        let before_break = text("\t\tA");
        let error = validate_tabs(
            &before_break,
            &[Break::mandatory(2)],
            &[true, true, false],
            &[
                TabStop::new(InlineExtent::from_units(500), TabAlignment::Start)
                    .expect("valid stop"),
            ],
        )
        .expect_err("two tabs before the break need two stops");
        assert_eq!(error.code(), InputErrorCode::InsufficientTabStops);
    }
}
