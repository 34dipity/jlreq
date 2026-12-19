// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pages and columns: a finished layout cut along the block axis.
//!
//! A `TextLayout` is one continuous run of lines.
//! A page, a column, a text frame is a bounded piece of the block axis, and cutting one run into several is break selection on the other axis — which `jlreq_core::flow` does exactly the way the inline axis chooses a line ending, as a shortest path over the places a break may fall.
//!
//! What this layer adds over the core's is the unit.
//! The core works in the caller's own integers; this crate's public boundary is physical `f32` quantized to 26.6, so [`RegionPlan`] takes the numbers a caller has and [`Region`] gives them back in the same shape [`TextLine`](crate::TextLine) reports its own extents in.
//!
//! What neither layer does is design a page.
//! JLReq §2 states how a 基本版面 (kihon-hanmen) is specified and §4 how headings, notes, illustrations and tables are placed on one, and this library answers for neither; every number here is the caller's own measurement, the way every advance already is.

use core::ops::Range;

use crate::result::Diagnostic;
use crate::units::{block_extent, non_negative, positive, raw_block_extent, to_f32};
use crate::{DiagnosticSeverity, LayoutError, OptionKind, ResourceLimits, TextLayout};

/// How a finished layout is cut into regions along the block axis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionPlan {
    inner: jlreq_core::RegionPlan,
}

impl RegionPlan {
    /// Begin a plan whose regions each offer `extent` of block axis.
    ///
    /// # Errors
    ///
    /// `layout.invalid-option` when the extent is not a finite positive value 26.6 fixed point can hold.
    pub fn try_new(extent: f32) -> Result<RegionPlanBuilder, LayoutError> {
        Ok(RegionPlanBuilder {
            inner: jlreq_core::RegionPlan::builder(block_extent(
                positive(extent, OptionKind::LineExtent)?.raw(),
            )),
        })
    }

    /// The block extent every region offers once the stated leading ones are past.
    #[must_use]
    pub fn extent(&self) -> f32 {
        to_f32(raw_block_extent(self.inner.extent()))
    }

    /// The most regions this plan has, when it is capped.
    #[must_use]
    pub const fn count(&self) -> Option<usize> {
        self.inner.count()
    }

    /// What stands between two lines of one region, and never before the first.
    #[must_use]
    pub fn line_gap(&self) -> f32 {
        to_f32(raw_block_extent(self.inner.line_gap()))
    }

    /// The fewest lines of a paragraph that may stand at the foot of a region.
    #[must_use]
    pub const fn orphan(&self) -> u16 {
        self.inner.orphan()
    }

    /// The fewest lines of a paragraph that may stand at the head of a region.
    #[must_use]
    pub const fn widow(&self) -> u16 {
        self.inner.widow()
    }
}

/// Builds a [`RegionPlan`], validating each number at the boundary it arrives at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionPlanBuilder {
    inner: jlreq_core::RegionPlanBuilder,
}

impl RegionPlanBuilder {
    /// State the leading regions whose extent differs from the rest: a first page a title shortened, a last column a figure narrowed.
    ///
    /// # Errors
    ///
    /// `layout.invalid-option` when a stated extent is not a finite positive value.
    pub fn extents<I>(mut self, values: I) -> Result<Self, LayoutError>
    where
        I: IntoIterator<Item = f32>,
    {
        let mut held = Vec::new();
        for value in values {
            held.push(block_extent(positive(value, OptionKind::LineExtent)?.raw()));
        }
        self.inner = self.inner.extents(held);
        Ok(self)
    }

    /// Cap the number of regions.
    /// Lines that do not fit are reported, not dropped.
    #[must_use]
    pub fn count(mut self, value: usize) -> Self {
        self.inner = self.inner.count(value);
        self
    }

    /// What stands between two lines of one region.
    ///
    /// # Errors
    ///
    /// `layout.invalid-option` when the gap is not a finite non-negative value.
    pub fn line_gap(mut self, value: f32) -> Result<Self, LayoutError> {
        self.inner = self
            .inner
            .line_gap(block_extent(non_negative(value, OptionKind::LineGap)?));
        Ok(self)
    }

    /// The fewest lines of a paragraph that may stand at the foot of a region.
    #[must_use]
    pub fn orphan(mut self, lines: u16) -> Self {
        self.inner = self.inner.orphan(lines);
        self
    }

    /// The fewest lines of a paragraph that may stand at the head of a region.
    #[must_use]
    pub fn widow(mut self, lines: u16) -> Self {
        self.inner = self.inner.widow(lines);
        self
    }

    /// The budget the block-axis search is charged against.
    #[must_use]
    pub fn limits(mut self, value: ResourceLimits) -> Self {
        self.inner = self.inner.limits(value.core());
        self
    }

    /// Validate the plan's own numbers.
    ///
    /// # Errors
    ///
    /// Whatever `jlreq_core::RegionPlanBuilder::build` reports: a region offering nothing,
    /// a negative gap, or a plan capped at no regions at all.
    pub fn build(self) -> Result<RegionPlan, LayoutError> {
        Ok(RegionPlan {
            inner: self.inner.build()?,
        })
    }
}

/// One region of a flowed layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Region {
    lines: Range<usize>,
    block_extent: jlreq_core::BlockExtent,
    offered: jlreq_core::BlockExtent,
}

impl Region {
    /// The lines of the layout this region holds, as indices into [`TextLayout::lines`](crate::TextLayout::lines).
    #[must_use]
    pub fn lines(&self) -> Range<usize> {
        self.lines.clone()
    }

    /// What those lines consume: their own extents and one gap between each pair.
    #[must_use]
    pub fn block_extent(&self) -> f32 {
        to_f32(raw_block_extent(self.block_extent))
    }

    /// The same value in 26.6 fixed point.
    #[must_use]
    pub const fn block_extent_fixed(&self) -> jlreq_core::BlockExtent {
        self.block_extent
    }

    /// What the plan gave this region.
    #[must_use]
    pub fn offered(&self) -> f32 {
        to_f32(raw_block_extent(self.offered))
    }

    /// The same value in 26.6 fixed point.
    #[must_use]
    pub const fn offered_fixed(&self) -> jlreq_core::BlockExtent {
        self.offered
    }
}

/// A layout cut into regions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flow {
    regions: Vec<Region>,
    placed: Range<usize>,
    diagnostics: Vec<Diagnostic>,
}

impl Flow {
    /// The regions, in order.
    #[must_use]
    pub fn regions(&self) -> &[Region] {
        &self.regions
    }

    /// Which lines of the layout were placed.
    /// Always every line unless the plan capped the
    /// region count, in which case `layout.regions-exhausted` names the first one left out.
    #[must_use]
    pub fn placed(&self) -> Range<usize> {
        self.placed.clone()
    }

    /// What the flow could not do, in the order it met it.
    #[must_use]
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }
}

impl TextLayout {
    /// Cut this layout's lines into regions along the block axis: pages, or columns.
    ///
    /// A region is a bounded piece of the block axis and nothing more — where the regions then go, side by side as columns or one after another as pages, is the consumer's.
    /// A paragraph's own ordinal is carried into the search, so [`RegionPlanBuilder::orphan`] and [`RegionPlanBuilder::widow`] mean what they say.
    ///
    /// A forced region break is a mandatory break in the document: a line that begins a paragraph the caller opened with `DocumentBuilder::mandatory_break` may still share a region with what came before it, but see [`Self::flow_breaking_before`] for the case where it may not.
    ///
    /// # Errors
    ///
    /// `compose.transition-limit` when the search would consider more arrangements than the plan's [`ResourceLimits`] permits.
    pub fn flow(&self, plan: &RegionPlan) -> Result<Flow, LayoutError> {
        self.flow_breaking_before(plan, &[])
    }

    /// The same, with lines that must begin a region.
    ///
    /// The offsets are source byte offsets: every line whose own range begins at or after one of them, and whose predecessor began before it, begins a region.
    /// This is 改ページ and 改段 as a caller states them — the specification's own §4.1.4, which this library does not answer for and therefore does not decide *when* to apply.
    ///
    /// # Errors
    ///
    /// As [`Self::flow`].
    pub fn flow_breaking_before(
        &self,
        plan: &RegionPlan,
        offsets: &[usize],
    ) -> Result<Flow, LayoutError> {
        let mut run = Vec::with_capacity(self.lines().len());
        let mut previous_start = None;
        for line in self.lines() {
            let range = line.range();
            let mut held = jlreq_core::FlowLine::new(
                range.clone(),
                line.block_extent_fixed(),
                line.paragraph_index(),
            )?;
            if previous_start.is_some_and(|previous| {
                offsets
                    .iter()
                    .any(|offset| previous < *offset && *offset <= range.start)
            }) {
                held = held.starting_a_region();
            }
            previous_start = Some(range.start);
            run.push(held);
        }
        let flowed = jlreq_core::flow(&run, &plan.inner)?;
        Ok(Flow {
            regions: flowed
                .regions()
                .iter()
                .map(|region| Region {
                    lines: region.lines(),
                    block_extent: region.block_extent(),
                    offered: region.offered(),
                })
                .collect(),
            placed: flowed.placed(),
            diagnostics: flowed
                .diagnostics()
                .iter()
                .map(|diagnostic| Diagnostic {
                    code: diagnostic.code(),
                    severity: DiagnosticSeverity::Warning,
                    range: diagnostic.range(),
                    message: flow_message(diagnostic.code()),
                    jlreq: diagnostic
                        .jlreq()
                        .and_then(jlreq_core::trace::RuleAddress::section),
                })
                .collect(),
        })
    }
}

/// The one sentence each block-axis diagnostic carries.
///
/// The core states a code and a range; this layer states the text, the way it does for every other diagnostic a caller reads.
fn flow_message(code: &str) -> &'static str {
    match code {
        "layout.region-overfull" => {
            "a region carries a line taller than the block extent it was offered"
        },
        "layout.regions-exhausted" => {
            "the plan ran out of regions before the layout ran out of lines"
        },
        _ => "the block-axis flow reported something this build has no sentence for",
    }
}
