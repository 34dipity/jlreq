// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use alloc::{vec, vec::Vec};
use core::ops::Range;

use crate::arith::{clamped_wide_difference, clamped_wide_sum};
use crate::axis::{
    Block, BlockExtent, BlockOffset, Inline, InlineExtent, InlineOffset, WideExtent, WideOffset,
};
use crate::construct::{ConstructKind, Ruby, RubyKind};
use crate::index::{ConstructIndex, TypedIndex as _};
use crate::layout::{
    Attachment, ClusterPlacement, CoordinateTransform, Diagnostic, DiagnosticCode, Layout, Line,
    PlacementOrigin, Severity,
};
use crate::model::{ClusterRole, Frame, Size, WritingMode};
use crate::paragraph::{Paragraph, TabAlignment, Widow};
use crate::style::{
    GroupRubyDistribution, GroupedNumeralBeforeWestern, InseparableKind, IterationMarkAtLineHead,
    JukugoRubyLayout, KinsokuLevel, LineHeadOpeningBracket, RelaxationMechanism, Remainder, Style,
};
use crate::trace::{Categories, Fact, Trace};

use super::adjustment::{ExpansionWindow, TabAnchor, boundary_site, line_site, parallel_unit_at};
use super::composition::{
    LineBodyInput, LineContext, LineInput, ParagraphInput, RenderedLineBody, body_pressure_at,
    render_line_body_with_pressure,
};
use super::cost::{WIDOW_SHORTFALL_CHARGE, repeated_charge};
use super::distribution::{RemainderRule, proportional_distribution};
use super::ruby::{
    BaseDistributionOnLine, GroupRubyBasePlan, RubyBodyContext, RubyBodyInterval, RubyOverhang,
    RubySide, base_distribution_plan_on_line, class_of_cluster_with_style, is_western_word_space,
    phonetic_jukugo_plan, ruby_annotation_metrics, ruby_base_width, ruby_body_context,
    ruby_line_leading_separation, ruby_neighbor_overhang_allowance, ruby_span_overhang,
    short_jukugo_readings, uses_actual_phonetic_placement, visit_ruby_spans_overlapping,
};
use super::search::cluster_index_at_or_after;
use super::special::single_cluster_character;

#[cfg(kani)]
mod kani_laws;

#[cfg(test)]
#[cfg(jlreq_lean_vectors)]
mod lean_vectors;

#[cfg(test)]
mod actual_trace_tests {
    use super::{
        PlannedRubyAttachments, PlannedRubyConstruct, PlannedRubySpan, RubySpanId, RubySpanKey,
        RubyTraceWitness,
    };
    use crate::axis::{BlockExtent, InlineExtent};
    use crate::index::{ConstructIndex, TypedIndex as _};
    use alloc::{vec, vec::Vec};

    const FIRST_SPAN: usize = 0;
    const SECOND_SPAN: usize = 1;
    const ABSENT_SPAN: usize = 2;

    fn witness(ordinal: usize) -> RubyTraceWitness {
        RubyTraceWitness {
            id: RubySpanId {
                construct: ConstructIndex::new(0),
                ordinal,
            },
            before_allowance: InlineExtent::zero(),
            after_allowance: InlineExtent::zero(),
        }
    }

    fn saved_spans() -> PlannedRubyAttachments {
        let spans = [FIRST_SPAN, SECOND_SPAN].map(|ordinal| PlannedRubySpan {
            key: RubySpanKey {
                id: witness(ordinal).id,
                base_range: 0..0,
                annotation_range: 0..0,
                distribution: None,
            },
            base_body: None,
            reading_hull: None,
            clusters: Vec::new(),
            block_extent: BlockExtent::zero(),
            ruby_em: InlineExtent::zero(),
        });
        PlannedRubyAttachments {
            constructs: vec![PlannedRubyConstruct {
                construct: ConstructIndex::new(0),
                spans: Vec::from(spans),
                events: Vec::new(),
            }],
        }
    }

    #[test]
    fn actual_trace_witnesses_require_unique_complete_span_ids() -> Result<(), crate::ComposeError>
    {
        let plan = saved_spans();
        let negative = RubyTraceWitness {
            before_allowance: InlineExtent::from_units(i32::MIN),
            ..witness(FIRST_SPAN)
        };
        let cases = [
            (vec![witness(FIRST_SPAN), witness(SECOND_SPAN)], true),
            (vec![witness(FIRST_SPAN)], false),
            (
                vec![
                    witness(FIRST_SPAN),
                    witness(SECOND_SPAN),
                    witness(ABSENT_SPAN),
                ],
                false,
            ),
            (vec![witness(FIRST_SPAN), witness(FIRST_SPAN)], false),
            (vec![witness(FIRST_SPAN), witness(ABSENT_SPAN)], false),
            (vec![negative, witness(SECOND_SPAN)], false),
        ];
        for (witnesses, admitted) in cases {
            let invalid = crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid);
            let expected = if admitted { Ok(()) } else { Err(invalid) };
            if plan.validate_trace_witnesses(&witnesses) != expected {
                return Err(invalid);
            }
        }
        Ok(())
    }
}

/// The line-head indent after applying §3.1.5 to its first visible bracket.
pub(super) fn line_head_indent(paragraph: &Paragraph, style: &Style, line: LineContext) -> i32 {
    let ordinary = if line.index == 0 {
        paragraph.first_line_indent()
    } else {
        InlineExtent::zero()
    };
    let bracket = line
        .start
        .checked_add(1)
        .filter(|next| *next < line.end && is_western_word_space(paragraph, line.start))
        .unwrap_or(line.start);
    let half = paragraph
        .text
        .clusters()
        .get(bracket)
        .filter(|_| {
            class_of_cluster_with_style(paragraph, style, bracket) == crate::spec::OPENING_BRACKET
        })
        .map(|cluster| {
            cluster
                .size_override()
                .unwrap_or_else(|| paragraph.text.size())
                .half_rounded_up()
                .inline()
        });
    let indent = match (half, line.index == 0, style.line_head_opening_bracket()) {
        (Some(half), _, LineHeadOpeningBracket::Pattern2) => ordinary.clamped_add(half),
        (Some(half), true, LineHeadOpeningBracket::Pattern3) => ordinary
            .checked_sub(half)
            .unwrap_or_else(InlineExtent::zero)
            .max(InlineExtent::zero()),
        _ => ordinary,
    };
    indent.units()
}

/// Whether the cluster at `ordinal` is a tab sign **of the line** in §3.6.3's sense.
///
/// §3.6.3 corresponds the signs of a line with the stops of that line, and both halves of that sentence are about the line's own inline axis.
/// A tate-chu-yoko run runs across that axis and a warichu's and a furiwake's sublines run beside it, so each of those structures holds one position on the line however many characters it holds,
/// and a coordinate inside one is not a position a stop can name.
/// A sign standing there is therefore not a sign of the line: it takes no stop, sets the advance it was shaped with, and never chooses §3.6.3's cut — including where it is the structure's first character, which is set in the structure like every other one (`docs/decisions/tab-line-correspondence.md`).
pub(super) fn is_line_tab_sign(paragraph: &Paragraph, ordinal: usize) -> bool {
    paragraph.line_tabs.get(ordinal).copied().unwrap_or(false)
}

pub(super) struct ResolvedTabs {
    pub(super) advances: Vec<InlineExtent>,
    pub(super) stops: Vec<Option<usize>>,
    /// The distance from each tab to the place where its stop puts the text.
    pub(super) gaps: Vec<WideExtent<Inline>>,
    pub(super) complete: bool,
    pub(super) expansion: super::adjustment::ExpansionPlan,
}

pub(super) struct LineTabInputs<'a> {
    pub(super) style: &'a Style,
    pub(super) advances: &'a [InlineExtent],
    pub(super) reservations: &'a [InlineExtent],
    pub(super) adjustments: &'a [i32],
    pub(super) origin: WideOffset<Inline>,
}

impl LineTabInputs<'_> {
    fn reservation(&self, local: usize) -> InlineExtent {
        self.reservations
            .get(local)
            .copied()
            .unwrap_or_else(InlineExtent::zero)
    }

    fn initial_resolution(&self, line: LineContext) -> Result<ResolvedTabs, crate::ComposeError> {
        let result = ResolvedTabs {
            advances: self.advances.to_vec(),
            stops: vec![None; self.advances.len()],
            gaps: vec![WideExtent::zero(); self.advances.len()],
            complete: true,
            expansion: super::adjustment::ExpansionPlan::linear(ExpansionWindow::WholeLine),
        };
        if line.start.checked_add(self.advances.len()) != Some(line.end) {
            return Err(crate::ComposeError::invariant(
                crate::InvariantId::ClusterSourceInvalid,
            ));
        }
        Ok(result)
    }

    fn tail_adjustment(&self, next_local: usize) -> WideExtent<Inline> {
        WideExtent::from_wide(i64::from(
            next_local
                .checked_sub(1)
                .and_then(|last| self.adjustments.get(last))
                .copied()
                .unwrap_or(0_i32),
        ))
    }
}

pub(super) struct JointTabInputs<'a> {
    pub(super) ordinary: &'a LineTabInputs<'a>,
    pub(super) charges: &'a [WideExtent<Inline>],
    pub(super) reservations: &'a [WideExtent<Inline>],
}

impl JointTabInputs<'_> {
    fn validate(
        &self,
        paragraph: &Paragraph,
        line: LineContext,
    ) -> Result<(), crate::ComposeError> {
        if line.end > paragraph.text.clusters().len() {
            return Err(crate::ComposeError::invariant(
                crate::InvariantId::ClusterSourceInvalid,
            ));
        }
        if self.charges.is_empty() && self.reservations.is_empty() {
            return Ok(());
        }
        let count = self.ordinary.advances.len();
        let lengths = self.charges.len() == count
            && self.reservations.len() == count
            && (self.ordinary.reservations.is_empty() || self.ordinary.reservations.len() == count)
            && (self.ordinary.adjustments.is_empty() || self.ordinary.adjustments.len() == count);
        let nonnegative = self
            .charges
            .iter()
            .chain(self.reservations)
            .all(|value| *value >= WideExtent::zero());
        if !lengths || !nonnegative {
            return Err(crate::ComposeError::invariant(
                crate::InvariantId::ClusterSourceInvalid,
            ));
        }
        Ok(())
    }

    fn charge(&self, consumed: &Range<usize>) -> Result<WideExtent<Inline>, crate::ComposeError> {
        let charge = body_pressure_at(self.charges, consumed)?;
        if self.reservations.is_empty() {
            return Ok(charge);
        }
        let refuse = || crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid);
        let meanings = self.reservations.get(consumed.clone()).ok_or_else(refuse)?;
        let mut remaining = charge;
        for meaning in meanings {
            if *meaning > remaining {
                return Err(refuse());
            }
            remaining = remaining.clamped_sub(*meaning);
        }
        Ok(charge)
    }
}

pub(super) fn resolve_line_tabs(
    input: LineInput<'_>,
    advances: &[InlineExtent],
    reservations: &[InlineExtent],
) -> Result<ResolvedTabs, crate::ComposeError> {
    let LineInput {
        paragraph,
        style,
        context: line,
    } = input;

    let origin =
        WideOffset::<Inline>::from_wide(i64::from(line_head_indent(paragraph, style, line)))
            .advanced_by(WideExtent::from_wide(i64::from(
                ruby_line_leading_separation(input)?,
            )));
    resolve_line_tabs_from_origin(
        paragraph,
        line,
        &LineTabInputs {
            style,
            advances,
            reservations,
            adjustments: &[],
            origin,
        },
    )
}

pub(super) fn resolve_line_tabs_from_origin(
    paragraph: &Paragraph,
    line: LineContext,
    inputs: &LineTabInputs<'_>,
) -> Result<ResolvedTabs, crate::ComposeError> {
    resolve_line_tabs_with_pressure(
        paragraph,
        line,
        &JointTabInputs {
            ordinary: inputs,
            charges: &[],
            reservations: &[],
        },
    )
}

pub(super) fn resolve_line_tabs_with_pressure(
    paragraph: &Paragraph,
    line: LineContext,
    inputs: &JointTabInputs<'_>,
) -> Result<ResolvedTabs, crate::ComposeError> {
    inputs.validate(paragraph, line)?;
    let mut result = inputs.ordinary.initial_resolution(line)?;
    let mut cursor = inputs.ordinary.origin;
    let mut next_stop = 0;
    let mut local = 0;
    let mut prefix_first = Some(0);
    let refuse = || crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid);
    while local < result.advances.len() {
        let ordinal = line.start.checked_add(local).ok_or_else(refuse)?;
        let next_local = line_unit_next_local(paragraph, &(line.start..line.end), local)?.get();
        let charge = inputs.charge(&(local..next_local))?;
        let tab_cursor = cursor;
        let advance = result.advances.get_mut(local).ok_or_else(refuse)?;
        let is_tab = is_line_tab_sign(paragraph, ordinal);
        let anchor = if is_tab {
            let own_reservation = inputs.ordinary.reservation(local);
            let stop = select_tab_stop(&paragraph.tab_stops, next_stop, cursor);
            if let Some((index, stop)) = stop {
                next_stop = index.checked_add(1).ok_or_else(refuse)?;
                *result.stops.get_mut(local).ok_or_else(refuse)? = Some(index);
                let field = resolve_field_anchor(
                    paragraph,
                    line,
                    inputs,
                    FieldAnchorRequest {
                        start: local.checked_add(1).ok_or_else(refuse)?,
                        alignment: stop.alignment(),
                    },
                )?;
                let floor = advance_line_unit(
                    cursor,
                    own_reservation,
                    charge,
                    inputs.ordinary.tail_adjustment(next_local),
                );
                let anchor = ResolvedAnchor::new(*stop, field, floor, own_reservation);
                *result.gaps.get_mut(local).ok_or_else(refuse)? =
                    cursor.extent_to(anchor.target).max(WideExtent::zero());
                *advance = resolved_tab_advance_with_pressure(
                    cursor,
                    anchor.target,
                    own_reservation,
                    charge,
                );
                Some(anchor)
            } else {
                result.complete = false;
                *advance = paragraph.text.size().inline().clamped_add(own_reservation);
                None
            }
        } else {
            None
        };
        cursor = advance_line_unit(
            cursor,
            *advance,
            charge,
            inputs.ordinary.tail_adjustment(next_local),
        );
        if is_tab {
            let observed = observe_tab_expansion(
                paragraph,
                line,
                inputs,
                AnchorObservation {
                    anchor,
                    field_start: cursor,
                    next: next_local,
                    prefix_first,
                    tab_cursor,
                },
            )?;
            prefix_first = observed.prefix_first;
            result.expansion = result.expansion.intersect(observed.plan);
        }
        local = next_local;
    }
    Ok(result)
}

fn select_tab_stop(
    stops: &[crate::paragraph::TabStop],
    next_stop: usize,
    cursor: WideOffset<Inline>,
) -> Option<(usize, &crate::paragraph::TabStop)> {
    stops
        .iter()
        .enumerate()
        .skip(next_stop)
        .find(|(_, stop)| WideOffset::from_wide(i64::from(stop.position_units())) > cursor)
}

pub(super) fn line_unit_next_local(
    paragraph: &Paragraph,
    line: &Range<usize>,
    local: usize,
) -> Result<core::num::NonZeroUsize, crate::ComposeError> {
    let refuse = || crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid);
    if line.end > paragraph.text.clusters().len() {
        return Err(refuse());
    }
    let ordinal = line.start.checked_add(local).ok_or_else(refuse)?;
    let unit = parallel_unit_at(paragraph, ordinal, line)?;
    let next = unit
        .as_ref()
        .map_or_else(|| ordinal.checked_add(1), |unit| Some(unit.range().end))
        .ok_or_else(refuse)?;
    next.checked_sub(line.start)
        .filter(|next_local| *next_local > local && next <= line.end)
        .and_then(core::num::NonZeroUsize::new)
        .ok_or_else(refuse)
}

pub(super) fn resolved_tab_advance(
    cursor: WideOffset<Inline>,
    target: WideOffset<Inline>,
    reservation: InlineExtent,
) -> InlineExtent {
    cursor
        .extent_to(target.retreated_by(WideExtent::from_extent(reservation)))
        .max(WideExtent::zero())
        .narrow()
        .clamped_add(reservation)
}

pub(super) fn resolved_tab_advance_with_pressure(
    cursor: WideOffset<Inline>,
    target: WideOffset<Inline>,
    reservation: InlineExtent,
    charge: WideExtent<Inline>,
) -> InlineExtent {
    resolved_tab_advance(cursor.advanced_by(charge), target, reservation)
}

pub(super) fn advance_line_unit(
    cursor: WideOffset<Inline>,
    advance: InlineExtent,
    charge: WideExtent<Inline>,
    tail: WideExtent<Inline>,
) -> WideOffset<Inline> {
    cursor
        .advanced_by(WideExtent::from_extent(advance))
        .advanced_by(charge)
        .advanced_by(tail)
}

pub(super) fn field_anchor_offset(
    alignment: TabAlignment,
    extent: WideExtent<Inline>,
) -> WideExtent<Inline> {
    match alignment {
        TabAlignment::Start => WideExtent::zero(),
        TabAlignment::Center => extent.half_trunc(),
        TabAlignment::End | TabAlignment::Character(_) => extent,
    }
}

struct FieldAnchor {
    offset: WideExtent<Inline>,
    geometry: FieldGeometry,
}

enum FieldGeometry {
    Ordinary,
    Character(FieldMarker),
    Center(CenterField),
}

struct CenterField {
    extent: WideExtent<Inline>,
    members: Range<usize>,
}

struct FieldMarker {
    local: usize,
    members: Range<usize>,
}

struct ResolvedAnchor {
    alignment: TabAlignment,
    target: WideOffset<Inline>,
    stop: WideOffset<Inline>,
    geometry: FieldGeometry,
    floor: WideOffset<Inline>,
    reservation: InlineExtent,
}

impl ResolvedAnchor {
    fn new(
        stop: crate::paragraph::TabStop,
        field: FieldAnchor,
        floor: WideOffset<Inline>,
        reservation: InlineExtent,
    ) -> Self {
        let position = WideOffset::from_wide(i64::from(stop.position_units()));
        Self {
            alignment: stop.alignment(),
            target: position.retreated_by(field.offset),
            stop: position,
            geometry: field.geometry,
            floor,
            reservation,
        }
    }
}

struct AnchorObservation {
    anchor: Option<ResolvedAnchor>,
    field_start: WideOffset<Inline>,
    next: usize,
    prefix_first: Option<usize>,
    tab_cursor: WideOffset<Inline>,
}

struct FieldBodyRequest {
    members: Range<usize>,
    origin: WideOffset<Inline>,
}

struct ObservedTabExpansion {
    plan: super::adjustment::ExpansionPlan,
    prefix_first: Option<usize>,
}

fn observe_tab_expansion(
    paragraph: &Paragraph,
    line: LineContext,
    inputs: &JointTabInputs<'_>,
    observation: AnchorObservation,
) -> Result<ObservedTabExpansion, crate::ComposeError> {
    let next = observation.next;
    let fixed_floor = observation.anchor.as_ref().is_none_or(|anchor| {
        let origin_is_floor = observation.field_start == anchor.floor;
        let target_at_or_below_floor = anchor.target <= anchor.floor;
        origin_is_floor && target_at_or_below_floor
    });
    let plan = observe_tab_expansion_plan(paragraph, line, inputs, observation)?;
    Ok(ObservedTabExpansion {
        plan,
        prefix_first: if fixed_floor {
            Some(next)
        } else {
            plan.fixed_field_first()
        },
    })
}

fn observe_tab_expansion_plan(
    paragraph: &Paragraph,
    line: LineContext,
    inputs: &JointTabInputs<'_>,
    observation: AnchorObservation,
) -> Result<super::adjustment::ExpansionPlan, crate::ComposeError> {
    let AnchorObservation {
        anchor,
        field_start,
        next,
        prefix_first,
        tab_cursor,
    } = observation;
    let Some(anchor) = anchor else {
        return Ok(super::adjustment::ExpansionPlan::linear(
            ExpansionWindow::for_last_tab(TabAnchor::Unresolved, next),
        ));
    };
    let marker = match anchor.geometry {
        FieldGeometry::Center(field) => {
            return observe_center_expansion(
                paragraph,
                line,
                inputs,
                CenterObservation {
                    field,
                    field_start,
                    target: anchor.target,
                    stop: anchor.stop,
                    floor: anchor.floor,
                    reservation: anchor.reservation,
                    next,
                    prefix_first,
                    tab_cursor,
                },
            );
        },
        FieldGeometry::Character(marker) if field_start == anchor.target => {
            let body = render_tab_field(
                paragraph,
                line,
                inputs,
                &FieldBodyRequest {
                    members: marker.members,
                    origin: field_start,
                },
            )?;
            let member = line.start.checked_add(marker.local).ok_or_else(|| {
                crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid)
            })?;
            let position = body.placed.source_inline(member).ok_or_else(|| {
                crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid)
            })?;
            Some(super::adjustment::ObservedMarker {
                first: marker.local,
                position,
                stop: anchor.stop,
            })
        },
        FieldGeometry::Character(_) | FieldGeometry::Ordinary => None,
    };
    Ok(super::adjustment::ExpansionPlan::linear(
        ExpansionWindow::for_last_tab(
            TabAnchor::Resolved {
                alignment: anchor.alignment,
                field_start,
                target: anchor.target,
                marker,
            },
            next,
        ),
    ))
}

struct CenterObservation {
    field: CenterField,
    field_start: WideOffset<Inline>,
    target: WideOffset<Inline>,
    stop: WideOffset<Inline>,
    floor: WideOffset<Inline>,
    reservation: InlineExtent,
    next: usize,
    prefix_first: Option<usize>,
    tab_cursor: WideOffset<Inline>,
}

fn observe_center_expansion(
    paragraph: &Paragraph,
    line: LineContext,
    inputs: &JointTabInputs<'_>,
    observation: CenterObservation,
) -> Result<super::adjustment::ExpansionPlan, crate::ComposeError> {
    use super::adjustment::{CenterGrowth, ExpansionPlan};

    let CenterObservation {
        field,
        field_start,
        target,
        stop,
        floor,
        reservation,
        next,
        prefix_first,
        tab_cursor,
    } = observation;
    let ordinary = ExpansionPlan::linear(ExpansionWindow::WholeLine);
    if field.members.end != inputs.ordinary.advances.len()
        || !inputs.ordinary.adjustments.is_empty()
        || field_start != target
        || floor < WideOffset::zero()
        || field_start < floor
        || reservation < InlineExtent::zero()
    {
        return Ok(ordinary);
    }
    let request = FieldBodyRequest {
        members: field.members,
        origin: field_start,
    };
    let body = render_tab_field(paragraph, line, inputs, &request)?;
    let extent = tab_field_content_extent(&body, inputs, &request);
    if body.cursor > WideOffset::from_wide(i64::from(paragraph.line_extent_units()))
        || extent != field.extent
        || field_start.advanced_by(field_anchor_offset(TabAlignment::Center, extent)) != stop
        || request.origin.extent_to(body.cursor) < extent
        || inputs
            .ordinary
            .advances
            .get(request.members)
            .ok_or_else(|| {
                crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid)
            })?
            .iter()
            .any(|advance| *advance < InlineExtent::zero())
    {
        return Ok(ordinary);
    }
    let Some(growth) = CenterGrowth::new(extent, floor.extent_to(field_start)) else {
        return Ok(ordinary);
    };
    let tab_local = next
        .checked_sub(1)
        .ok_or_else(|| crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid))?;
    let prefix = if tab_cursor >= WideOffset::zero()
        && inputs.ordinary.origin >= WideOffset::zero()
        && inputs
            .ordinary
            .advances
            .iter()
            .take(next)
            .all(|advance| *advance >= InlineExtent::zero())
        && inputs
            .ordinary
            .reservations
            .iter()
            .take(next)
            .all(|held| *held >= InlineExtent::zero())
    {
        prefix_first.and_then(|first| {
            super::adjustment::PrefixExpansion::new(first, tab_local, tab_cursor, stop)
        })
    } else {
        None
    };
    Ok(match prefix {
        Some(prefix) => ExpansionPlan::centered_with_prefix(next, growth, Some(prefix)),
        None => ExpansionPlan::centered(next, growth),
    })
}

#[derive(Clone, Copy)]
struct FieldAnchorRequest {
    start: usize,
    alignment: TabAlignment,
}

fn resolve_field_anchor(
    paragraph: &Paragraph,
    line: LineContext,
    inputs: &JointTabInputs<'_>,
    request: FieldAnchorRequest,
) -> Result<FieldAnchor, crate::ComposeError> {
    let FieldAnchorRequest { start, alignment } = request;

    if alignment == TabAlignment::Start {
        return Ok(FieldAnchor {
            offset: WideExtent::zero(),
            geometry: FieldGeometry::Ordinary,
        });
    }
    let advances = inputs.ordinary.advances;
    let end = (line.start..line.end)
        .enumerate()
        .skip(start)
        .find_map(|(local, ordinal)| is_line_tab_sign(paragraph, ordinal).then_some(local))
        .unwrap_or(advances.len());
    if start == end {
        return Ok(FieldAnchor {
            offset: WideExtent::zero(),
            geometry: FieldGeometry::Ordinary,
        });
    }
    let mut marker = None;
    if let TabAlignment::Character(character) = alignment {
        let invalid = || crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid);
        let members = paragraph
            .text
            .clusters()
            .get(line.start..line.end)
            .ok_or_else(invalid)?;
        for (local, cluster) in members.iter().enumerate().take(end).skip(start) {
            let source = paragraph
                .text
                .source()
                .get(cluster.range())
                .ok_or_else(invalid)?;
            if source.contains(character) {
                marker = Some(local);
                break;
            }
        }
    }
    let body = FieldBodyRequest {
        members: start..end,
        origin: WideOffset::zero(),
    };
    let field = render_tab_field(paragraph, line, inputs, &body)?;
    let extent = if let Some(marker) = marker {
        let member = line.start.checked_add(marker).ok_or_else(|| {
            crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid)
        })?;
        let point = field.placed.source_inline(member).ok_or_else(|| {
            crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid)
        })?;
        WideOffset::zero().extent_to(point)
    } else {
        tab_field_content_extent(&field, inputs, &body)
    };
    let geometry = match alignment {
        TabAlignment::Center => FieldGeometry::Center(CenterField {
            extent,
            members: start..end,
        }),
        TabAlignment::Character(_) => marker.map_or(FieldGeometry::Ordinary, |local| {
            FieldGeometry::Character(FieldMarker {
                local,
                members: start..end,
            })
        }),
        TabAlignment::Start | TabAlignment::End => FieldGeometry::Ordinary,
    };
    Ok(FieldAnchor {
        offset: field_anchor_offset(alignment, extent),
        geometry,
    })
}

fn tab_field_content_extent(
    body: &RenderedLineBody,
    inputs: &JointTabInputs<'_>,
    request: &FieldBodyRequest,
) -> WideExtent<Inline> {
    field_content_extent(
        body.cursor,
        request.origin,
        request
            .members
            .end
            .checked_sub(1)
            .and_then(|local| inputs.ordinary.reservations.get(local))
            .copied()
            .unwrap_or_else(InlineExtent::zero),
        request
            .members
            .end
            .checked_sub(1)
            .and_then(|local| inputs.reservations.get(local))
            .copied()
            .unwrap_or_else(WideExtent::zero),
    )
}

pub(super) fn field_content_extent(
    cursor: WideOffset<Inline>,
    origin: WideOffset<Inline>,
    reservation: InlineExtent,
    meaning: WideExtent<Inline>,
) -> WideExtent<Inline> {
    origin.extent_to(
        cursor
            .retreated_by(WideExtent::from_extent(reservation))
            .retreated_by(meaning),
    )
}

fn render_tab_field(
    paragraph: &Paragraph,
    line: LineContext,
    inputs: &JointTabInputs<'_>,
    request: &FieldBodyRequest,
) -> Result<RenderedLineBody, crate::ComposeError> {
    let members = &request.members;
    let field_advances: Vec<_> = inputs
        .ordinary
        .advances
        .get(members.clone())
        .ok_or_else(|| crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid))?
        .iter()
        .copied()
        .map(InlineExtent::units)
        .collect();
    let field_adjustments = inputs
        .ordinary
        .adjustments
        .get(members.clone())
        .unwrap_or(&[]);
    let field_charges = if inputs.charges.is_empty() {
        &[]
    } else {
        inputs.charges.get(members.clone()).ok_or_else(|| {
            crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid)
        })?
    };
    let field_start = line
        .start
        .checked_add(members.start)
        .ok_or_else(|| crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid))?;
    let field_end = line
        .start
        .checked_add(members.end)
        .ok_or_else(|| crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid))?;
    render_line_body_with_pressure(
        &LineBodyInput {
            paragraph,
            style: inputs.ordinary.style,
            context: LineContext {
                start: field_start,
                end: field_end,
                index: line.index,
            },
            advances: &field_advances,
            adjustments: field_adjustments,
            initial_origin: request.origin,
        },
        field_charges,
        &mut Trace::off(),
    )
}

pub(super) fn measure_line(
    input: ParagraphInput<'_>,
    start: usize,
    end: usize,
    line_number: usize,
) -> Result<i64, crate::ComposeError> {
    let ParagraphInput { paragraph, style } = input;

    let start_cluster = cluster_index_at_or_after(paragraph, start);
    let end_cluster = cluster_index_at_or_after(paragraph, end);
    let line = LineContext {
        start: start_cluster,
        end: end_cluster,
        index: line_number,
    };
    let indent = i64::from(line_head_indent(paragraph, style, line));
    let leading = ruby_line_leading_separation(line.with_style(paragraph, style))?;
    let cursor = clamped_wide_sum(indent, i64::from(leading));
    let planned = super::jidori::plan_line(paragraph, style, line)?;
    let resolved = resolve_line_tabs(
        line.with_style(paragraph, style),
        &planned.advances,
        &planned.reservations,
    )?;
    if !resolved.complete {
        return Ok(i64::MAX);
    }
    let occupied = resolved.advances.iter().fold(cursor, |sum, advance| {
        clamped_wide_sum(sum, i64::from(advance.units()))
    });
    Ok(super::ruby::width_with_sentence_space(line.with_style(paragraph, style), occupied).0)
}

/// Say which stop a tab reached and what the reach cost.
///
/// `usize::MAX` for `stop` means no stop was left, which the event renders as an absence rather than as a number a reader would take for a stop ordinal.
struct TabReach {
    line: u32,
    local: usize,
    line_start: usize,
    ordinal: usize,
    stop: usize,
    from: i64,
    to: i64,
    advance: InlineExtent,
}

fn record_tab(paragraph: &Paragraph, reach: &TabReach, trace: &mut Trace) {
    if !trace.wants(Categories::TABS) {
        return;
    }
    trace.push(
        boundary_site(paragraph, reach.line, reach.line_start, reach.local),
        Fact::TabResolved {
            ordinal: reach.ordinal,
            stop: (reach.stop != usize::MAX).then_some(reach.stop),
            from: reach.from,
            to: reach.to,
            advance: reach.advance,
        },
    );
}

pub(super) struct TabRecording<'a> {
    pub(super) line: LineContext,
    pub(super) body: &'a PlacedBody,
}

pub(super) fn record_resolved_tabs(
    paragraph: &Paragraph,
    recording: &TabRecording<'_>,
    resolved: &ResolvedTabs,
    trace: &mut Trace,
) -> Result<(), crate::ComposeError> {
    let line = recording.line;
    for (local, advance) in resolved.advances.iter().copied().enumerate() {
        let ordinal = line.start.checked_add(local).ok_or_else(|| {
            crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid)
        })?;
        if is_line_tab_sign(paragraph, ordinal) {
            let cursor = recording.body.source_inline(ordinal).ok_or_else(|| {
                crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid)
            })?;
            let next = cursor.advanced_by(WideExtent::from_extent(advance));
            record_tab(
                paragraph,
                &TabReach {
                    local,
                    line: line.ordinal(),
                    line_start: line.start,
                    ordinal,
                    stop: resolved
                        .stops
                        .get(local)
                        .copied()
                        .flatten()
                        .unwrap_or(usize::MAX),
                    from: WideOffset::zero().extent_to(cursor).units(),
                    to: WideOffset::zero().extent_to(next).units(),
                    advance,
                },
                trace,
            );
        }
    }
    Ok(())
}

/// What the last line's shortfall against the paragraph's widow minimum costs the second search.
///
/// `docs/decisions/widow-threshold.md`'s third reading: the charge is **shortfall proportional**, not a flat one, so that among arrangements none of which can meet the minimum the search still prefers the one that comes closest to it.
/// It is charged only in the second search `buy_off_a_widow` runs, where the arrangement is taken only if it has the line count the paragraph naturally takes, so the charge steers among the arrangements §3.5.4 is talking about and never buys one of a different shape.
pub(super) fn widow_penalty(widow: Widow, paragraph: &Paragraph, start: usize, end: usize) -> u64 {
    let Widow::MinimumClusters(minimum) = widow else {
        return 0;
    };
    let first = cluster_index_at_or_after(paragraph, start);
    let last = cluster_index_at_or_after(paragraph, end);
    let count = (first..last).len();
    repeated_charge((count..usize::from(minimum)).len(), WIDOW_SHORTFALL_CHARGE)
}

pub(super) fn add_widow_diagnostic(paragraph: &Paragraph, layout: &mut Layout) {
    let Widow::MinimumClusters(minimum) = paragraph.widow else {
        return;
    };
    let Some(last) = layout.lines.last() else {
        return;
    };
    if last.clusters.len() < usize::from(minimum) {
        layout.diagnostics.push(Diagnostic {
            code: DiagnosticCode::Widow,
            severity: Severity::Warning,
            range: Some(last.range.clone()),
        });
    }
}

pub(super) fn break_is_legal(paragraph: &Paragraph, style: &Style, offset: usize) -> bool {
    if offset == paragraph.text.source().len() {
        return true;
    }
    let after_ordinal = cluster_index_at_or_after(paragraph, offset);
    let Some(before_ordinal) = after_ordinal.checked_sub(1) else {
        return true;
    };
    let Some([before_cluster, after_cluster, ..]) = paragraph.text.clusters().get(before_ordinal..)
    else {
        return true;
    };

    if is_line_tab_sign(paragraph, after_ordinal) {
        return true;
    }

    let raw_before = class_of_cluster_with_style(paragraph, style, before_ordinal);
    let raw_after = class_of_cluster_with_style(paragraph, style, after_ordinal);
    let before_character = single_cluster_character(paragraph, before_cluster);
    let after_character = single_cluster_character(paragraph, after_cluster);

    class_pair_allows_break(
        style,
        crate::spec::ClassPair::new(raw_before, raw_after),
        (before_character, after_character),
        before_cluster.role(),
    )
}

/// Apply the common prohibitions before the C.3 exceptions and the Table 2 lookup.
fn class_pair_allows_break(
    style: &Style,
    pair: crate::spec::ClassPair,
    characters: (Option<char>, Option<char>),
    before_role: Option<ClusterRole>,
) -> bool {
    let crate::spec::ClassPair {
        before: raw_before,
        after: raw_after,
    } = pair;
    let (before_character, after_character) = characters;
    if common_prohibition(raw_before, raw_after) {
        return false;
    }

    if c_3_relaxes_boundary(style, pair, characters) {
        return true;
    }

    let before = reclassified_break_class(style, raw_before, before_character);
    let after = reclassified_break_class(style, raw_after, after_character);
    let Some(cell) = crate::spec::table_two_cell(before, after) else {
        return true;
    };
    if cell.prohibited {
        return false;
    }

    match (before, after) {
        (8, 8) => !inseparable_member_pair(before_character, after_character),
        (24, 27) => {
            style.grouped_numeral_before_western() == GroupedNumeralBeforeWestern::Breakable
        },
        (27, 13) => {
            before_role != Some(ClusterRole::QuantitySymbol)
                && !before_character.is_some_and(|character| character.is_ascii_digit())
        },
        _ => cell.levels & kinsoku_level_bit(style.kinsoku_level()) == 0,
    }
}

/// Whether a prohibition no §C.3 level relaxes holds between two characters of these classes.
///
/// §C.3 names four that are common to every level: a break after an opening bracket (cl-01), and a break before a closing bracket (cl-02), a full stop (cl-06) or a comma (cl-07).
/// A warichu's own brackets are held the same way, a break after cl-28 and a break before cl-29, because §3.1.8 and §3.1.7 state those in the sentences that state cl-01's and cl-02's, and no level lists either.
/// The classes are the ones the characters have, before any reclassification, and the question is asked before any level's list, so no relaxation reaches these boundaries from the other side ([line-break-relaxation-reach](https://github.com/34dipity/jlreq/blob/main/docs/decisions/line-break-relaxation-reach.md)).
pub(super) const fn common_prohibition(before: u8, after: u8) -> bool {
    matches!(
        before,
        crate::spec::OPENING_BRACKET | crate::spec::WARICHU_OPENING_BRACKET
    ) || matches!(
        after,
        crate::spec::CLOSING_BRACKET
            | crate::spec::FULL_STOP
            | crate::spec::COMMA
            | crate::spec::WARICHU_CLOSING_BRACKET
    )
}

pub(super) const fn kinsoku_level_bit(level: KinsokuLevel) -> u8 {
    match level {
        KinsokuLevel::VeryLoose => 0b0001,
        KinsokuLevel::Loose => 0b0010,
        KinsokuLevel::Strict => 0b0100,
        KinsokuLevel::VeryStrict => 0b1000,
    }
}

/// The class Table 2 is asked at for a character of `class`, after §C.2 notes 1 to 3.
///
/// U+3005 that is an iteration mark (cl-09) on the line is an ideograph (cl-19) wherever `kinsoku.iteration_mark_at_line_head` lets it begin a line, at every level but very strict.
/// Under `kinsoku.relaxation_mechanism = reclassify` that is the whole of what the loose and strict lists' entry for the mark does, as the reclassification of a prolonged sound mark (cl-10) to katakana (cl-16) and of a small kana (cl-11) to its own script's kana is the whole of what their entries do; under `matrix` the lists relax both boundaries beside the mark and the class is never asked there.
/// Each note reaches the character only in the class it names, so a 々 a construct has given the class of a reference mark or of an ornamented or ruby character complex keeps that class ([line-break-relaxation-reach](https://github.com/34dipity/jlreq/blob/main/docs/decisions/line-break-relaxation-reach.md)).
pub(super) fn reclassified_break_class(style: &Style, class: u8, character: Option<char>) -> u8 {
    if class == 9
        && character == Some('々')
        && style.iteration_mark_at_line_head() != IterationMarkAtLineHead::Prohibited
        && style.kinsoku_level() != KinsokuLevel::VeryStrict
    {
        return 19;
    }
    if style.relaxation_mechanism() == RelaxationMechanism::Reclassify
        && style.kinsoku_level() != KinsokuLevel::VeryStrict
    {
        if class == 10 {
            return 16;
        }
        if class == 11 {
            return if character.is_some_and(crate::spec::is_hiragana) {
                15
            } else {
                16
            };
        }
    }
    class
}

/// Whether the style's §C.3 level relaxes the boundary between two characters of these classes, whatever Table 2 states there.
///
/// A level relaxes what its list names, on either side of the boundary.
/// An entry that names a character names it as a member of a class — the middle dot of cl-05, the two leaders of cl-08, the iteration mark of cl-09 and the percent sign of cl-13 — and reaches it only where it has that class on the line, so a character a construct or a declared role has put in another class is not relaxed on its account; `characters` are the two single code points, and a Wide or Narrow form stands for the character the classification reads it as.
/// The entries §C.2 notes 1 to 3 restate as a reclassification — U+3005 at loose and strict, a prolonged sound mark (cl-10) and a small kana (cl-11) at every level that lists them — relax a boundary here only under `kinsoku.relaxation_mechanism = matrix`; under `reclassify` [`reclassified_break_class`] is the whole of them.
/// At `very-loose`, U+3005 belongs to the listed iteration marks under either mechanism.
/// The same-kind exception requires two cl-08 members.
/// C.2 note 12 keeps consecutive Western characters together even when their text repeats.
/// The prohibitions [`common_prohibition`] states are asked before this and are never relaxed ([line-break-relaxation-reach](https://github.com/34dipity/jlreq/blob/main/docs/decisions/line-break-relaxation-reach.md)).
pub(super) fn c_3_relaxes_boundary(
    style: &Style,
    pair: crate::spec::ClassPair,
    characters: (Option<char>, Option<char>),
) -> bool {
    let crate::spec::ClassPair { before, after } = pair;

    let (before_character, after_character) = characters;
    let either_class = |classes: &[u8]| classes.contains(&before) || classes.contains(&after);
    let named = |own: u8, character: Option<char>, class: u8, members: &[char]| {
        own == class && character.is_some_and(|character| members.contains(&character))
    };
    let either_member = |class: u8, members: &[char]| {
        named(before, before_character, class, members)
            || named(after, after_character, class, members)
    };
    let both_members = |class: u8, member: char| {
        named(before, before_character, class, &[member])
            && named(after, after_character, class, &[member])
    };
    let matrix = style.relaxation_mechanism() == RelaxationMechanism::Matrix;
    let iteration_relaxed = matrix
        && style.iteration_mark_at_line_head() != IterationMarkAtLineHead::Prohibited
        && either_member(crate::spec::ITERATION_MARK, &['々']);
    let matrix_kana =
        matrix && either_class(&[crate::spec::PROLONGED_SOUND_MARK, crate::spec::SMALL_KANA]);

    match style.kinsoku_level() {
        KinsokuLevel::VeryLoose => {
            either_class(&[
                crate::spec::HYPHEN,
                crate::spec::DIVIDING_PUNCTUATION,
                crate::spec::MIDDLE_DOT,
                crate::spec::ITERATION_MARK,
                crate::spec::PREFIXED_ABBREVIATION,
                crate::spec::POSTFIXED_ABBREVIATION,
            ]) || matrix_kana
                || (before == crate::spec::INSEPARABLE
                    && after == crate::spec::INSEPARABLE
                    && cl_08_same_kind(style, before_character, after_character))
        },
        KinsokuLevel::Loose => {
            either_class(&[crate::spec::HYPHEN])
                || either_member(crate::spec::MIDDLE_DOT, &['・', '･'])
                || both_members(crate::spec::INSEPARABLE, '…')
                || both_members(crate::spec::INSEPARABLE, '‥')
                || iteration_relaxed
                || matrix_kana
                || either_member(crate::spec::POSTFIXED_ABBREVIATION, &['%', '％'])
        },
        KinsokuLevel::Strict => iteration_relaxed || matrix_kana,
        KinsokuLevel::VeryStrict => false,
    }
}

const fn inseparable_member_pair(before: Option<char>, after: Option<char>) -> bool {
    matches!(
        (before, after),
        (Some('—'), Some('—'))
            | (Some('…'), Some('…'))
            | (Some('‥'), Some('‥'))
            | (Some('〳' | '〴'), Some('〵'))
    )
}

/// Whether two inseparable characters (cl-08) are "of the same kind".
///
/// §E.2 note 4 and §C.3's very-loose level both turn on the word 種類 and neither defines it.
/// `InseparableKind` is what a caller answers with, and it is asked here rather than at each of the two sites so that the word means one thing in both: a library that read 種類 one way for the expansion and another for the relaxation would be answering a question nobody asked.
///
/// An identical character is its own kind under either answer; the two part at exactly the six ordered pairs drawn from the vertical kana repeat marks where the code points differ.
/// [inseparable-character-kind](https://github.com/34dipity/jlreq/blob/main/docs/decisions/inseparable-character-kind.md) argues the default.
pub(super) fn cl_08_same_kind(style: &Style, before: Option<char>, after: Option<char>) -> bool {
    match (before, after) {
        (Some(before), Some(after)) if before == after => true,
        (Some(before), Some(after)) => {
            style.inseparable_kind() == InseparableKind::MarkFamily
                && matches!(before, '〳' | '〴' | '〵')
                && matches!(after, '〳' | '〴' | '〵')
        },
        _ => false,
    }
}

pub(super) fn local_orientation(
    paragraph: &Paragraph,
    ordinal: usize,
    frame: Frame,
) -> (WritingMode, CoordinateTransform) {
    if paragraph.writing_mode == WritingMode::HorizontalTb {
        return (WritingMode::HorizontalTb, CoordinateTransform::Identity);
    }
    if paragraph
        .find_construct_containing(ordinal, |construct| {
            matches!(construct.structure(), ConstructKind::TateChuYoko(_))
        })
        .is_some()
    {
        return (WritingMode::HorizontalTb, CoordinateTransform::TateChuYoko);
    }
    if frame == Frame::Proportional
        || paragraph
            .find_construct_containing(ordinal, |construct| {
                matches!(construct.structure(), ConstructKind::Script { .. })
            })
            .is_some()
    {
        (
            WritingMode::VerticalRl,
            CoordinateTransform::RotateClockwise,
        )
    } else {
        (WritingMode::VerticalRl, CoordinateTransform::Identity)
    }
}

pub(super) const fn annotation_transform(mode: WritingMode, frame: Frame) -> CoordinateTransform {
    inline_turn(mode, matches!(frame, Frame::Proportional))
}

const fn inline_turn(mode: WritingMode, horizontal_run: bool) -> CoordinateTransform {
    match (mode, horizontal_run) {
        (WritingMode::HorizontalTb, _) | (WritingMode::VerticalRl, false) => {
            CoordinateTransform::Identity
        },
        (WritingMode::VerticalRl, true) => CoordinateTransform::RotateClockwise,
    }
}

/// The clusters a line's body places, each beside the exact inline position the one it reports is clamped from.
///
/// A position on a line can pass `i32::MAX`, and an annotation stands at an offset from its base that can bring it back inside the range, so an annotation is set from its base's exact position and clamped once, never from the position the base reports (`docs/decisions/integer-contract-edges.md`).
#[derive(Debug, Default)]
pub(super) struct PlacedBody {
    /// The placements, in the order the line placed them.
    pub(super) clusters: Vec<ClusterPlacement>,
    /// The exact inline position of each placement, in the same order.
    pub(super) exact_inline: Vec<WideOffset<Inline>>,
}

impl PlacedBody {
    pub(super) fn source_inline(&self, member: usize) -> Option<WideOffset<Inline>> {
        if self.clusters.len() != self.exact_inline.len() {
            return None;
        }
        self.clusters
            .iter()
            .zip(&self.exact_inline)
            .find_map(|(placement, inline)| {
                (placement.origin == PlacementOrigin::Cluster(member)).then_some(*inline)
            })
    }

    /// A body with room for `capacity` placements.
    pub(super) fn with_capacity(capacity: usize) -> Self {
        Self {
            clusters: Vec::with_capacity(capacity),
            exact_inline: Vec::with_capacity(capacity),
        }
    }

    /// Place one cluster at the exact inline position `exact`.
    ///
    /// `place` builds the placement around the position it reports, `exact` clamped, and the exact position is kept beside it.
    pub(super) fn push(
        &mut self,
        exact: WideOffset<Inline>,
        place: impl FnOnce(InlineOffset) -> ClusterPlacement,
    ) {
        self.clusters.push(place(exact.narrow()));
        self.exact_inline.push(exact);
    }
}

/// The exact numbers of a placed line that everything set against the line is computed from, where the line reports them clamped (`docs/decisions/integer-contract-edges.md`).
pub(super) struct ExactLine<'a> {
    /// The line's exact block origin.
    pub(super) block_origin: WideOffset<Block>,
    /// The exact inline position of each of the line's clusters, in the order of `Line::clusters`.
    pub(super) positions: &'a [WideOffset<Inline>],
    pub(super) ruby: Option<PlannedRubyAttachments>,
}

#[derive(Clone)]
pub(super) struct RubyLineView<'a> {
    pub(super) source_range: Range<usize>,
    pub(super) clusters: &'a [ClusterPlacement],
    pub(super) exact_inline: &'a [WideOffset<Inline>],
}

impl<'a> RubyLineView<'a> {
    fn from_line(line: &'a Line, exact_inline: &'a [WideOffset<Inline>]) -> Self {
        Self {
            source_range: line.range.clone(),
            clusters: &line.clusters,
            exact_inline,
        }
    }
}

pub(super) struct RubyAttachmentsInput<'a> {
    pub(super) paragraph: &'a Paragraph,
    pub(super) style: &'a Style,
    pub(super) context: LineContext,
    pub(super) line: RubyLineView<'a>,
}

pub(super) struct RubyTraceBudget {
    pub(super) categories: Categories,
    pub(super) max_events: usize,
}

const TRUNCATION_WITNESS_EVENTS: usize = 1;

pub(super) const fn ruby_trace_event_limit(max_events: usize) -> usize {
    match max_events.checked_add(TRUNCATION_WITNESS_EVENTS) {
        Some(limit) => limit,
        None => max_events,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct RubySpanId {
    construct: ConstructIndex,
    ordinal: usize,
}

impl RubySpanId {
    pub(super) const fn construct(self) -> ConstructIndex {
        self.construct
    }
}

pub(super) struct RubyDistributionOverrides {
    plans: Vec<(RubySpanId, RubySpanOverride)>,
}

enum RubySpanOverride {
    Group(Option<GroupRubyBasePlan>),
    Absolute(WideOffset<Inline>),
}

impl RubyDistributionOverrides {
    pub(super) const fn new() -> Self {
        Self { plans: Vec::new() }
    }

    pub(super) fn insert(
        &mut self,
        id: RubySpanId,
        plan: Option<GroupRubyBasePlan>,
    ) -> Result<(), crate::ComposeError> {
        if self.plans.iter().any(|(present, _)| *present == id) {
            return Err(crate::ComposeError::invariant(
                crate::InvariantId::ClusterSourceInvalid,
            ));
        }
        self.plans.push((id, RubySpanOverride::Group(plan)));
        Ok(())
    }

    pub(super) fn set_anchor(&mut self, id: RubySpanId, start: WideOffset<Inline>) {
        match self.plans.iter_mut().find(|(present, _)| *present == id) {
            Some((_, plan)) => *plan = RubySpanOverride::Absolute(start),
            None => self.plans.push((id, RubySpanOverride::Absolute(start))),
        }
    }

    fn get(&self, id: RubySpanId) -> Option<&RubySpanOverride> {
        self.plans
            .iter()
            .find_map(|(present, plan)| (*present == id).then_some(plan))
    }
}

pub(super) struct RubySpanGeometry<'a> {
    pub(super) id: RubySpanId,
    pub(super) base_source: &'a Range<usize>,
    pub(super) annotation_range: &'a Range<usize>,
    pub(super) distribution: Option<GroupRubyDistribution>,
    pub(super) base_body: Option<RubyBodyInterval>,
    pub(super) reading_hull: Option<RubyBodyInterval>,
    pub(super) ruby_em: InlineExtent,
}

pub(super) struct RubyTraceWitness {
    pub(super) id: RubySpanId,
    pub(super) before_allowance: InlineExtent,
    pub(super) after_allowance: InlineExtent,
}

pub(super) struct RubyActualTraceInput<'a> {
    pub(super) paragraph: &'a Paragraph,
    pub(super) context: LineContext,
    pub(super) budget: &'a RubyTraceBudget,
    pub(super) witnesses: &'a [RubyTraceWitness],
}

pub(super) struct PlannedRubyAttachments {
    constructs: Vec<PlannedRubyConstruct>,
}

impl PlannedRubyAttachments {
    pub(super) fn spans(&self) -> impl Iterator<Item = RubySpanGeometry<'_>> {
        self.constructs.iter().flat_map(|construct| {
            construct.spans.iter().map(|span| RubySpanGeometry {
                id: span.key.id,
                base_source: &span.key.base_range,
                annotation_range: &span.key.annotation_range,
                distribution: span.key.distribution,
                base_body: span.base_body,
                reading_hull: span.reading_hull,
                ruby_em: span.ruby_em,
            })
        })
    }

    pub(super) fn record_actual_events(
        &mut self,
        input: &RubyActualTraceInput<'_>,
    ) -> Result<(), crate::ComposeError> {
        self.validate_trace_witnesses(input.witnesses)?;
        let planned_events: Result<Vec<_>, _> = self
            .constructs
            .iter()
            .map(|construct| actual_ruby_events(input, construct))
            .collect();
        for (construct, saved_events) in self.constructs.iter_mut().zip(planned_events?) {
            construct.events = saved_events;
        }
        Ok(())
    }

    fn validate_trace_witnesses(
        &self,
        witnesses: &[RubyTraceWitness],
    ) -> Result<(), crate::ComposeError> {
        let refuse = || crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid);
        if witnesses.len() != self.spans().count() {
            return Err(refuse());
        }
        for witness in witnesses {
            let mut matching_spans = self.spans().filter(|span| span.id == witness.id);
            if witness.before_allowance < InlineExtent::zero()
                || witness.after_allowance < InlineExtent::zero()
                || matching_spans.next().is_none()
                || matching_spans.next().is_some()
            {
                return Err(refuse());
            }
        }
        for span in self.spans() {
            let mut matching_witnesses = witnesses.iter().filter(|witness| witness.id == span.id);
            if matching_witnesses.next().is_none() || matching_witnesses.next().is_some() {
                return Err(refuse());
            }
        }
        Ok(())
    }
}

fn actual_ruby_events(
    input: &RubyActualTraceInput<'_>,
    construct: &PlannedRubyConstruct,
) -> Result<Vec<crate::trace::Event>, crate::ComposeError> {
    let refuse = || crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid);
    let owner = input
        .paragraph
        .constructs
        .get(construct.construct.get())
        .ok_or_else(refuse)?;
    let ConstructKind::Ruby(ruby) = owner.structure() else {
        return Err(refuse());
    };
    let mut trace = Trace::with_categories(input.budget.categories);
    trace.set_max_events(ruby_trace_event_limit(input.budget.max_events));
    trace.enter(crate::trace::Phase::Placement);
    if !trace.wants(Categories::RUBY) {
        return Ok(trace.take_events());
    }
    for span in &construct.spans {
        if span.key.id.construct() != construct.construct {
            return Err(refuse());
        }
        record_actual_ruby_span(input, ruby, span, &mut trace)?;
    }
    Ok(trace.take_events())
}

fn record_actual_ruby_span(
    input: &RubyActualTraceInput<'_>,
    ruby: &Ruby,
    span: &PlannedRubySpan,
    trace: &mut Trace,
) -> Result<(), crate::ComposeError> {
    let refuse = || crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid);
    let witness = input
        .witnesses
        .iter()
        .find(|witness| witness.id == span.key.id)
        .ok_or_else(refuse)?;
    let clusters = cluster_index_at_or_after(input.paragraph, span.key.base_range.start)
        ..cluster_index_at_or_after(input.paragraph, span.key.base_range.end);
    let base_width = span
        .base_body
        .map_or_else(WideExtent::zero, |body| body.start.extent_to(body.end));
    let annotation_width = span.reading_hull.map_or_else(WideExtent::zero, |reading| {
        reading.start.extent_to(reading.end)
    });
    let site = line_site(
        input.paragraph,
        input.context.ordinal(),
        clusters.start,
        clusters.end,
    );
    trace.push(
        site.clone(),
        Fact::RubyPlanned {
            construct: span.key.id.construct().get(),
            kind: ruby.kind(),
            base_clusters: clusters
                .end
                .checked_sub(clusters.start)
                .ok_or_else(refuse)?,
            annotation_clusters: annotation_cluster_count(
                ruby.annotation(),
                &span.key.annotation_range,
            ),
            base_width: base_width.units(),
            annotation_width: annotation_width.units(),
            surplus: base_width
                .clamped_sub(annotation_width)
                .max(WideExtent::zero())
                .units(),
        },
    );
    if let Some(fact) = actual_ruby_overhang(span, witness) {
        trace.push(site, fact);
    }
    Ok(())
}

fn actual_ruby_overhang(span: &PlannedRubySpan, witness: &RubyTraceWitness) -> Option<Fact> {
    let base = span.base_body?;
    let reading = span.reading_hull?;
    let before_taken = reading
        .start
        .extent_to(base.start)
        .max(WideExtent::zero())
        .narrow()
        .min(witness.before_allowance);
    let after_taken = base
        .end
        .extent_to(reading.end)
        .max(WideExtent::zero())
        .narrow()
        .min(witness.after_allowance);
    Some(Fact::RubyOverhang {
        construct: span.key.id.construct().get(),
        before_allowance: witness.before_allowance.units(),
        after_allowance: witness.after_allowance.units(),
        before_taken: before_taken.units(),
        after_taken: after_taken.units(),
    })
}

struct PlannedRubyConstruct {
    construct: ConstructIndex,
    spans: Vec<PlannedRubySpan>,
    events: Vec<crate::trace::Event>,
}

struct RubyConstructInput<'a> {
    input: &'a RubyAttachmentsInput<'a>,
    construct: ConstructIndex,
    ruby: &'a Ruby,
    overrides: Option<&'a RubyDistributionOverrides>,
}

pub(super) fn plan_ruby_attachments(
    input: &RubyAttachmentsInput<'_>,
    budget: &RubyTraceBudget,
    overrides: Option<&RubyDistributionOverrides>,
) -> Result<PlannedRubyAttachments, crate::ComposeError> {
    let mut ordinals = Vec::new();
    input.paragraph.collect_constructs_overlapping(
        input.context.start,
        input.context.end,
        &mut ordinals,
    );
    let mut planned = PlannedRubyAttachments {
        constructs: Vec::new(),
    };
    for ordinal in ordinals {
        let Some(construct) = input.paragraph.constructs.get(ordinal) else {
            continue;
        };
        let ConstructKind::Ruby(ruby) = construct.structure() else {
            continue;
        };
        let construct_input = RubyConstructInput {
            input,
            construct: ConstructIndex::new(ordinal),
            ruby,
            overrides,
        };
        let events = if overrides.is_some() {
            Vec::new()
        } else {
            plan_ruby_events(&construct_input, budget)?
        };
        let spans = collect_ruby_spans(&construct_input)?;
        planned.constructs.push(PlannedRubyConstruct {
            construct: construct_input.construct,
            spans,
            events,
        });
    }
    Ok(planned)
}

fn plan_ruby_events(
    input: &RubyConstructInput<'_>,
    budget: &RubyTraceBudget,
) -> Result<Vec<crate::trace::Event>, crate::ComposeError> {
    let mut trace = Trace::with_categories(budget.categories);
    trace.set_max_events(ruby_trace_event_limit(budget.max_events));
    trace.enter(crate::trace::Phase::Placement);
    record_ruby_context(
        &RubyRecordContext {
            paragraph: input.input.paragraph,
            style: input.input.style,
            context: ruby_record_line(
                input.input.paragraph,
                &input.input.line,
                input.input.context.index,
            ),
        },
        input.construct.get(),
        input.ruby,
        &mut trace,
    )?;
    Ok(trace.take_events())
}

fn collect_ruby_spans(
    input: &RubyConstructInput<'_>,
) -> Result<Vec<PlannedRubySpan>, crate::ComposeError> {
    let ruby = input.ruby;
    let mut spans = Vec::new();
    match ruby.kind() {
        RubyKind::Group => add_ruby_span(
            input,
            &mut spans,
            &RubySpan {
                annotation: ruby.annotation(),
                base_range: ruby.base(),
                annotation_range: 0..ruby.annotation().source().len(),
                distribution: Some(input.input.style.group_ruby_distribution()),
            },
        )?,
        RubyKind::Mono => collect_ruby_runs(input, &mut spans)?,
        RubyKind::Jukugo => {
            if input.input.style.jukugo_ruby_layout() == JukugoRubyLayout::Phonetic {
                if input.overrides.is_some()
                    && uses_actual_phonetic_placement(
                        input.input.paragraph,
                        input.input.style,
                        ruby,
                    )
                {
                    collect_ruby_runs(input, &mut spans)?;
                    return Ok(spans);
                }
                if let Some(phonetic) = plan_phonetic_ruby_spans(input)? {
                    return Ok(phonetic);
                }
            }
            let per_base = short_jukugo_readings(ruby);
            if !per_base && ruby_range_fits_view(&ruby.base(), &input.input.line) {
                add_ruby_span(
                    input,
                    &mut spans,
                    &RubySpan {
                        annotation: ruby.annotation(),
                        base_range: ruby.base(),
                        annotation_range: 0..ruby.annotation().source().len(),
                        distribution: Some(GroupRubyDistribution::Jis),
                    },
                )?;
            } else {
                collect_ruby_runs(input, &mut spans)?;
            }
        },
    }
    Ok(spans)
}

fn collect_ruby_runs(
    input: &RubyConstructInput<'_>,
    spans: &mut Vec<PlannedRubySpan>,
) -> Result<(), crate::ComposeError> {
    for run in input.ruby.runs() {
        if ruby_range_fits_view(&run.base(), &input.input.line) {
            add_ruby_span(
                input,
                spans,
                &RubySpan {
                    annotation: input.ruby.annotation(),
                    base_range: run.base(),
                    annotation_range: run.annotation(),
                    distribution: None,
                },
            )?;
        }
    }
    Ok(())
}

const fn ruby_range_fits_view(range: &Range<usize>, line: &RubyLineView<'_>) -> bool {
    line.source_range.start <= range.start && range.end <= line.source_range.end
}

fn plan_phonetic_ruby_spans(
    input: &RubyConstructInput<'_>,
) -> Result<Option<Vec<PlannedRubySpan>>, crate::ComposeError> {
    let paragraph = input.input.paragraph;
    let style = input.input.style;
    let line = &input.input.line;
    let start = cluster_index_at_or_after(paragraph, line.source_range.start);
    let end = cluster_index_at_or_after(paragraph, line.source_range.end);
    let Some(plan) = phonetic_jukugo_plan(
        LineContext {
            start,
            end,
            index: input.input.context.index,
        }
        .with_style(paragraph, style),
        input.ruby,
    ) else {
        return Ok(None);
    };
    let Some(first) = plan.runs.first() else {
        return Ok(None);
    };
    let Some(actual_start) = line
        .clusters
        .iter()
        .zip(line.exact_inline.iter().copied())
        .find_map(|(placement, inline)| {
            (placement.origin == PlacementOrigin::Cluster(first.base.start)).then_some(inline)
        })
    else {
        return Ok(None);
    };
    let offset = WideOffset::<Inline>::from_wide(first.base_start).extent_to(actual_start);
    let mut spans = Vec::new();
    for run in plan.runs {
        let context = RubySpanContext {
            paragraph,
            style,
            line: input.input.context,
            exact_inline: line.exact_inline,
            id: RubySpanId {
                construct: input.construct,
                ordinal: spans.len(),
            },
            overrides: input.overrides,
        };
        let span = RubySpan {
            annotation: input.ruby.annotation(),
            base_range: run.base_source,
            annotation_range: run.annotation,
            distribution: None,
        };
        let base_body = bounds_for_ruby_view(&context, line, &span.base_range)?;
        let materialized = empty_ruby_span(&context, &span, base_body);
        spans.push(materialize_ruby_span(
            &RubySpanInput {
                context: &context,
                line: line.clone(),
                span: &span,
            },
            materialized,
            WideOffset::<Inline>::from_wide(run.annotation_start).advanced_by(offset),
            &[],
        ));
    }
    Ok(Some(spans))
}

fn add_ruby_span(
    input: &RubyConstructInput<'_>,
    spans: &mut Vec<PlannedRubySpan>,
    span: &RubySpan<'_>,
) -> Result<(), crate::ComposeError> {
    let context = RubySpanContext {
        paragraph: input.input.paragraph,
        style: input.input.style,
        line: input.input.context,
        exact_inline: input.input.line.exact_inline,
        id: RubySpanId {
            construct: input.construct,
            ordinal: spans.len(),
        },
        overrides: input.overrides,
    };
    let span_input = RubySpanInput {
        context: &context,
        line: input.input.line.clone(),
        span,
    };
    let planned =
        plan_ruby_span(&span_input)?.unwrap_or_else(|| empty_ruby_span(&context, span, None));
    spans.push(planned);
    Ok(())
}

/// Place every annotation on a line whose body is placed, set every block coordinate on the line, and answer the line's exact block extent.
///
/// Each annotation's inline position is its base's exact position with the annotation's offset from it, clamped once, as `exact.positions` holds the bases' positions.
/// The body's block coordinates arrive as offsets from the line's block origin, and each annotation is placed the same way, against the body's edges.
/// Only once every annotation is placed is it known how much room the line takes for them, so this is where each block coordinate becomes the exact block origin with its offset and that room, clamped once (`docs/decisions/integer-contract-edges.md`).
/// The line's `block_extent` is its exact extent clamped, and the exact extent is the answer, because the next line's origin is the sum of exact extents and not of reported ones.
pub(super) struct AttachmentInput<'a> {
    pub(super) input: LineInput<'a>,
    pub(super) exact: ExactLine<'a>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct LineDepth {
    pub(super) full: WideExtent<Block>,
    pub(super) before: BlockExtent,
    pub(super) reserved: BlockExtent,
}

impl LineDepth {
    fn from_bands(body: BlockExtent, annotation: BlockExtent, mirrored: BlockExtent) -> Self {
        let full = WideExtent::from_extent(body)
            .clamped_add(WideExtent::from_extent(annotation))
            .clamped_add(WideExtent::from_extent(mirrored));
        Self {
            full,
            before: annotation,
            reserved: body,
        }
    }
}

pub(super) fn place_attachments(
    input: AttachmentInput<'_>,
    line: &mut Line,
    construct_ordinals: &mut Vec<usize>,
    trace: &mut Trace,
) -> Result<LineDepth, crate::ComposeError> {
    let AttachmentInput {
        input: settings,
        exact,
    } = input;
    let LineInput {
        paragraph, context, ..
    } = settings;
    let mut frame = AttachmentFrame {
        line,
        exact_inline: exact.positions,
        trace,
        attachment_extent: BlockExtent::zero(),
        mirrored_extent: BlockExtent::zero(),
        ruby_plans: exact.ruby.map(|ruby| ruby.constructs.into_iter()),
    };
    paragraph.collect_constructs_overlapping(context.start, context.end, construct_ordinals);
    for ordinal in construct_ordinals.iter().copied() {
        let Some(attachment) = paragraph.constructs.get(ordinal) else {
            continue;
        };
        frame.place_construct(settings, ordinal, attachment.structure())?;
    }
    let AttachmentFrame {
        line: placed_line,
        attachment_extent,
        mirrored_extent,
        ruby_plans,
        ..
    } = frame;
    if ruby_plans.is_some_and(|mut plans| plans.next().is_some()) {
        return Err(crate::ComposeError::invariant(
            crate::InvariantId::ClusterSourceInvalid,
        ));
    }
    let depth = LineDepth::from_bands(placed_line.block_extent, attachment_extent, mirrored_extent);
    placed_line.block_extent = depth.full.narrow();
    let annotation_side = match paragraph.writing_mode {
        WritingMode::HorizontalTb => WideExtent::from_extent(attachment_extent),
        WritingMode::VerticalRl => WideExtent::from_extent(attachment_extent).reflected(),
    };
    open_the_annotation_side(placed_line, exact.block_origin.advanced_by(annotation_side));
    Ok(depth)
}

struct AttachmentFrame<'a> {
    line: &'a mut Line,
    exact_inline: &'a [WideOffset<Inline>],
    trace: &'a mut Trace,
    attachment_extent: BlockExtent,
    mirrored_extent: BlockExtent,
    ruby_plans: Option<vec::IntoIter<PlannedRubyConstruct>>,
}

#[derive(Clone, Copy)]
struct EmphasisMark<'a> {
    construct: usize,
    range: &'a Range<usize>,
    mark: char,
}

#[derive(Clone, Copy)]
enum OrnamentKind {
    Reference,
    Script(crate::construct::ScriptPosition),
}

impl OrnamentKind {
    const fn mirrored(self) -> bool {
        matches!(
            self,
            Self::Script(crate::construct::ScriptPosition::Subscript)
        )
    }
}

impl AttachmentFrame<'_> {
    fn place_construct(
        &mut self,
        input: LineInput<'_>,
        ordinal: usize,
        kind: &ConstructKind,
    ) -> Result<(), crate::ComposeError> {
        match kind {
            ConstructKind::Ruby(ruby) => self.place_ruby(
                input,
                RubyConstruct {
                    construct: ordinal,
                    ruby,
                },
            )?,
            ConstructKind::Emphasis { range, mark } => self.place_emphasis(
                input,
                EmphasisMark {
                    construct: ordinal,
                    range,
                    mark: *mark,
                },
            ),
            ConstructKind::ReferenceMark { range, mark } => self.place_run(
                input,
                AttachedRun {
                    ordinal,
                    range,
                    mark,
                    kind: OrnamentKind::Reference,
                },
            ),
            ConstructKind::Script {
                range,
                annotation: mark,
                position,
            } => self.place_run(
                input,
                AttachedRun {
                    ordinal,
                    range,
                    mark,
                    kind: OrnamentKind::Script(*position),
                },
            ),
            ConstructKind::TateChuYoko(_)
            | ConstructKind::Warichu(_)
            | ConstructKind::Furiwake { .. }
            | ConstructKind::Jidori { .. }
            | ConstructKind::Formula(_) => {},
        }
        Ok(())
    }

    fn place_ruby(
        &mut self,
        input: LineInput<'_>,
        ruby: RubyConstruct<'_>,
    ) -> Result<(), crate::ComposeError> {
        let RubyConstruct {
            construct: ordinal,
            ruby,
        } = ruby;
        if let Some(plans) = &mut self.ruby_plans {
            let plan = plans.next().ok_or_else(|| {
                crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid)
            })?;
            if plan.construct != ConstructIndex::new(ordinal) {
                return Err(crate::ComposeError::invariant(
                    crate::InvariantId::ClusterSourceInvalid,
                ));
            }
            for event in plan.events {
                self.trace.push(event.site().clone(), event.fact().clone());
            }
            for span in plan.spans {
                self.attachment_extent =
                    self.attachment_extent.max(paint_ruby_span(self.line, span));
            }
        } else {
            place_ruby_attachments(
                input,
                self.line,
                RubyPlacement {
                    construct: ordinal,
                    ruby,
                    exact_inline: self.exact_inline,
                    attachment_extent: &mut self.attachment_extent,
                },
                self.trace,
            )?;
        }
        Ok(())
    }

    fn place_emphasis(&mut self, input: LineInput<'_>, emphasis: EmphasisMark<'_>) {
        let paragraph = input.paragraph;
        let LineContext {
            start: line_start,
            end: line_end,
            ..
        } = input.context;
        let line_ordinal = input.context.ordinal();
        let EmphasisMark {
            construct: ordinal,
            range,
            mark,
        } = emphasis;

        let start = self.line.attachments.len();
        let mut mark_size = InlineExtent::zero();
        for (placement, base_inline) in self
            .line
            .clusters
            .iter()
            .zip(self.exact_inline.iter().copied())
            .filter(|(placement, _)| ranges_overlap(&placement.range, range))
        {
            let size = placement.size.half_rounded_up();
            let inline = base_inline
                .advanced_by(
                    placement_inline_extent(placement)
                        .clamped_sub(WideExtent::from_extent(size.inline()))
                        .half_trunc(),
                )
                .narrow();
            self.line.attachments.push(Attachment {
                construct: ordinal,
                base_range: placement.range.clone(),
                range: 0..0,
                inline,
                block: attachment_block(paragraph, size),
                advance: InlineExtent::zero(),
                size,
                writing_mode: paragraph.writing_mode,
                transform: CoordinateTransform::Identity,
                symbol: Some(mark),
            });
            self.attachment_extent = self.attachment_extent.max(size.block());
            mark_size = size.inline();
        }
        if self.trace.wants(Categories::ORNAMENT) {
            self.trace.push(
                line_site(paragraph, line_ordinal, line_start, line_end),
                Fact::Emphasis {
                    construct: ordinal,
                    marks: (start..self.line.attachments.len()).len(),
                    size: mark_size,
                },
            );
        }
    }

    fn place_run(&mut self, input: LineInput<'_>, run: AttachedRun<'_>) {
        let placed = place_attached_run(input.paragraph, self.line, self.exact_inline, run);
        if run.kind.mirrored() {
            self.mirrored_extent = self.mirrored_extent.max(placed);
        } else {
            self.attachment_extent = self.attachment_extent.max(placed);
        }
        if self.trace.wants(Categories::ORNAMENT) {
            let fact = match run.kind {
                OrnamentKind::Reference => Fact::ReferenceMark {
                    construct: run.ordinal,
                    advance: annotation_run_advance(run.mark),
                    size: run.mark.size().inline(),
                },
                OrnamentKind::Script(_) => Fact::Script {
                    construct: run.ordinal,
                    mirrored: run.kind.mirrored(),
                    advance: annotation_run_advance(run.mark),
                    size: run.mark.size().inline(),
                },
            };
            self.trace.push(
                line_site(
                    input.paragraph,
                    input.context.ordinal(),
                    input.context.start,
                    input.context.end,
                ),
                fact,
            );
        }
    }
}

/// How wide one annotation run is, summed from its own clusters.
fn annotation_run_advance(annotation: &crate::ShapedText) -> InlineExtent {
    annotation
        .clusters()
        .iter()
        .fold(WideExtent::zero(), |sum, cluster| {
            sum.clamped_add(WideExtent::from_extent(cluster.advance()))
        })
        .narrow()
}

/// Move everything the line holds along the block axis to the line's exact origin and past the room its annotation needs.
///
/// The line reserves `attachment_extent` on the annotation side and `mirrored_extent` on the other, and both are part of `block_extent`.
/// Placement runs before either is known — a construct reached later on the same line can still raise them — so the body is placed against the line's own origin and the annotation is placed against it, and this is the one pass that can put them where the finished box says they are.
///
/// Afterwards the line's box holds everything the line draws, which is what [ADR 0031](https://github.com/34dipity/jlreq/blob/main/docs/adr/0031-a-line-reserves-annotation-space-on-the-wrong-side.md) decides and what `jlreq_core::verify`'s `attachment-escapes-its-line` states:
///
/// ```text
/// block_origin                    annotation      attachment_extent
/// block_origin + attachment       body            the line's own text
/// block_origin + attachment+body  mirrored        mirrored_extent
/// ```
///
/// One shift rather than three placements, because every block coordinate on the line was already correct *relative to the others*: the annotation touched the body's leading edge and the mirrored run touched its trailing one.
/// What was wrong was only where that whole arrangement sat relative to the line's own origin — the annotation fell outside the box on one side while the room for it stood empty on the other, so a line's ruby was drawn over the line before it and the first line's ruby fell outside the layout entirely.
///
/// Every block coordinate arrives here as an offset from the line's origin, which the line's own extents bound, and `shift` is exact: the line's exact block origin with the room its annotation needs, toward the annotation side.
/// So each coordinate is its exact value clamped once, never a clamped origin, or a clamped coordinate, moved by an offset.
fn open_the_annotation_side(line: &mut Line, shift: WideOffset<Block>) {
    for placement in &mut line.clusters {
        placement.block = shift.translated_by(placement.block).narrow();
    }
    for attachment in &mut line.attachments {
        attachment.block = shift.translated_by(attachment.block).narrow();
    }
}

/// A reference mark or script beside an exact base interval.
/// On a grid, §4.2.3 aligns the mark with the end of the target and protects the line start.
#[derive(Clone, Copy)]
struct AttachedRun<'a> {
    ordinal: usize,
    range: &'a Range<usize>,
    mark: &'a crate::model::ShapedText,
    kind: OrnamentKind,
}

#[derive(Clone, Copy)]
struct RubyConstruct<'a> {
    construct: usize,
    ruby: &'a Ruby,
}

fn mark_origin(
    end: WideOffset<Inline>,
    annotation_extent: WideExtent<Inline>,
) -> WideOffset<Inline> {
    end.retreated_by(annotation_extent).max(WideOffset::zero())
}

fn place_attached_run(
    paragraph: &Paragraph,
    line: &mut Line,
    exact_inline: &[WideOffset<Inline>],
    run: AttachedRun<'_>,
) -> BlockExtent {
    let AttachedRun {
        ordinal,
        range,
        mark,
        kind,
    } = run;

    let Some((start, end)) = bounds_for_range(line, exact_inline, range) else {
        return BlockExtent::zero();
    };
    let annotation_extent = mark
        .clusters()
        .iter()
        .fold(WideExtent::zero(), |sum, cluster| {
            sum.clamped_add(WideExtent::from_extent(cluster.advance()))
        });
    let mut inline = if paragraph.on_grid && matches!(kind, OrnamentKind::Reference) {
        mark_origin(end, annotation_extent)
    } else {
        start.advanced_by(
            start
                .extent_to(end)
                .clamped_sub(annotation_extent)
                .half_trunc(),
        )
    };
    let turn = match kind {
        OrnamentKind::Reference => None,
        OrnamentKind::Script(_) => {
            let horizontal = paragraph.constructs.iter().any(|construct| {
                matches!(construct.structure(), ConstructKind::TateChuYoko(span)
                    if span.start <= range.start && range.end <= span.end)
            });
            Some(inline_turn(paragraph.writing_mode, !horizontal))
        },
    };
    let mut extent = BlockExtent::zero();
    for cluster in mark.clusters() {
        let size = cluster.size_override().unwrap_or_else(|| mark.size());
        let block = if kind.mirrored() {
            mirrored_attachment_block(paragraph, line)
        } else {
            attachment_block(paragraph, size)
        };
        line.attachments.push(Attachment {
            construct: ordinal,
            base_range: range.clone(),
            range: cluster.range(),
            inline: inline.narrow(),
            block,
            advance: cluster.advance(),
            size,
            writing_mode: paragraph.writing_mode,
            transform: turn.unwrap_or_else(|| {
                annotation_transform(
                    paragraph.writing_mode,
                    cluster.frame_override().unwrap_or_else(|| mark.frame()),
                )
            }),
            symbol: None,
        });
        extent = extent.max(size.block());
        inline = inline.advanced_by(WideExtent::from_extent(cluster.advance()));
    }
    extent
}

/// One ruby run being placed: which construct it is, what it reads, the exact inline position of each of the line's clusters, and the extent the line is accumulating for everything on its annotation side.
struct RubyPlacement<'a> {
    construct: usize,
    ruby: &'a Ruby,
    exact_inline: &'a [WideOffset<Inline>],
    attachment_extent: &'a mut BlockExtent,
}

fn place_ruby_attachments(
    input: LineInput<'_>,
    line: &mut Line,
    placement: RubyPlacement<'_>,
    trace: &mut Trace,
) -> Result<(), crate::ComposeError> {
    let LineInput {
        paragraph,
        style,
        context: line_context,
    } = input;
    let line_index = line_context.index;

    let RubyPlacement {
        construct,
        ruby,
        exact_inline,
        attachment_extent,
    } = placement;
    record_ruby(input, line, RubyConstruct { construct, ruby }, trace)?;
    let context = RubySpanContext {
        paragraph,
        style,
        line: ruby_record_line(
            paragraph,
            &RubyLineView::from_line(line, exact_inline),
            line_index,
        ),
        exact_inline,
        id: RubySpanId {
            construct: ConstructIndex::new(construct),
            ordinal: 0,
        },
        overrides: None,
    };
    match ruby.kind() {
        RubyKind::Group => {
            *attachment_extent = (*attachment_extent).max(place_ruby_span(
                line,
                &context,
                &RubySpan {
                    annotation: ruby.annotation(),
                    base_range: ruby.base(),
                    annotation_range: 0..ruby.annotation().source().len(),
                    distribution: Some(style.group_ruby_distribution()),
                },
            )?);
        },
        RubyKind::Mono => {
            place_individual_ruby_runs(line, &context, ruby, attachment_extent)?;
        },
        RubyKind::Jukugo => {
            if style.jukugo_ruby_layout() == JukugoRubyLayout::Phonetic {
                if let Some(extent) = place_phonetic_jukugo(
                    input,
                    line,
                    exact_inline,
                    RubyConstruct { construct, ruby },
                ) {
                    *attachment_extent = (*attachment_extent).max(extent);
                    return Ok(());
                }
            }
            let per_base = short_jukugo_readings(ruby);
            if !per_base && range_fits_line(&ruby.base(), line) {
                *attachment_extent = (*attachment_extent).max(place_ruby_span(
                    line,
                    &context,
                    &RubySpan {
                        annotation: ruby.annotation(),
                        base_range: ruby.base(),
                        annotation_range: 0..ruby.annotation().source().len(),
                        distribution: Some(GroupRubyDistribution::Jis),
                    },
                )?);
            } else {
                place_individual_ruby_runs(line, &context, ruby, attachment_extent)?;
            }
        },
    }
    Ok(())
}

fn place_individual_ruby_runs(
    line: &mut Line,
    context: &RubySpanContext<'_>,
    ruby: &Ruby,
    attachment_extent: &mut BlockExtent,
) -> Result<(), crate::ComposeError> {
    for run in ruby.runs() {
        if range_fits_line(&run.base(), line) {
            *attachment_extent = (*attachment_extent).max(place_ruby_span(
                line,
                context,
                &RubySpan {
                    annotation: ruby.annotation(),
                    base_range: run.base(),
                    annotation_range: run.annotation(),
                    distribution: None,
                },
            )?);
        }
    }
    Ok(())
}

/// Say what a reading was set against, and what §3.3.8 let it hang over.
///
/// The ruby census, 37,030 requests, is among the largest of the fourteen censuses, and the readings published about it are the densest in `docs/decisions/`, yet nothing a caller could read said *why* a reading came out where it did.
/// These two events are that: the arithmetic each positioning starts from, and the permission the overhang actually used.
fn record_ruby(
    input: LineInput<'_>,
    line: &Line,
    construct: RubyConstruct<'_>,
    trace: &mut Trace,
) -> Result<(), crate::ComposeError> {
    let LineInput {
        paragraph,
        style,
        context: line_context,
    } = input;
    let line_index = line_context.index;
    let RubyConstruct { construct, ruby } = construct;

    if !trace.wants(Categories::RUBY) {
        return Ok(());
    }
    record_ruby_context(
        &RubyRecordContext {
            paragraph,
            style,
            context: ruby_record_line(paragraph, &RubyLineView::from_line(line, &[]), line_index),
        },
        construct,
        ruby,
        trace,
    )
}

struct RubyRecordContext<'a> {
    paragraph: &'a Paragraph,
    style: &'a Style,
    context: LineContext,
}

fn ruby_record_line(paragraph: &Paragraph, line: &RubyLineView<'_>, index: usize) -> LineContext {
    LineContext {
        start: cluster_index_at_or_after(paragraph, line.source_range.start),
        end: cluster_index_at_or_after(paragraph, line.source_range.end),
        index,
    }
}

fn record_ruby_context(
    input: &RubyRecordContext<'_>,
    construct: usize,
    ruby: &Ruby,
    trace: &mut Trace,
) -> Result<(), crate::ComposeError> {
    if !trace.wants(Categories::RUBY) {
        return Ok(());
    }
    let (paragraph, style) = (input.paragraph, input.style);
    let line_ordinal = match u32::try_from(input.context.index) {
        Ok(ordinal) => ordinal,
        Err(_) => u32::MAX,
    };
    visit_ruby_spans_overlapping(
        ParagraphInput { paragraph, style },
        input.context.start,
        input.context.end,
        |run, base, annotation| -> Result<(), crate::ComposeError> {
            let (line_start, line_end) = (input.context.start, input.context.end);
            if !core::ptr::eq(run, ruby) {
                return Ok(());
            }
            let clusters = cluster_index_at_or_after(paragraph, base.start)
                ..cluster_index_at_or_after(paragraph, base.end);
            if clusters.start < line_start || clusters.end > line_end {
                return Ok(());
            }
            let (annotation_clusters, annotation_width, _) =
                ruby_annotation_metrics(ruby.annotation(), &annotation);
            let base_width = ruby_base_width(paragraph, style, &clusters, &(line_start..line_end))
                .ok_or_else(|| {
                    crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid)
                })?;
            trace.push(
                line_site(paragraph, line_ordinal, clusters.start, clusters.end),
                Fact::RubyPlanned {
                    construct,
                    kind: ruby.kind(),
                    base_clusters: clusters.len(),
                    annotation_clusters,
                    base_width,
                    annotation_width,
                    surplus: clamped_wide_difference(base_width, annotation_width).max(0),
                },
            );
            let Some(overhang) = ruby_span_overhang(
                ParagraphInput { paragraph, style },
                &crate::pipeline::ruby::GroupRubyOnLine {
                    ruby,
                    base: &(base),
                    annotation: &(annotation),
                    line: &(line_start..line_end),
                },
            )?
            else {
                return Ok(());
            };
            let [before_allowance, after_allowance] = ruby_overhang_allowances(input, &overhang);
            trace.push(
                line_site(paragraph, line_ordinal, clusters.start, clusters.end),
                Fact::RubyOverhang {
                    construct,
                    before_allowance,
                    after_allowance,
                    before_taken: overhang.leading.min(before_allowance),
                    after_taken: overhang.trailing.min(after_allowance),
                },
            );
            Ok(())
        },
    )
}

fn ruby_overhang_allowances(input: &RubyRecordContext<'_>, overhang: &RubyOverhang) -> [i32; 2] {
    let paragraph = ParagraphInput {
        paragraph: input.paragraph,
        style: input.style,
    };
    let before = overhang.base.start.checked_sub(1).map_or(0_i32, |ordinal| {
        ruby_neighbor_overhang_allowance(paragraph, ordinal, RubySide::Leading, overhang.ruby_em)
    });
    let after = if overhang.base.end < input.context.end {
        ruby_neighbor_overhang_allowance(
            paragraph,
            overhang.base.end,
            RubySide::Trailing,
            overhang.ruby_em,
        )
    } else {
        0_i32
    };
    [before, after]
}

/// Set a jukugo ruby's reading as §3.3.7's phonetic layout plans it, the plan moved to where its first base character is.
///
/// That is the base character's exact inline position, which `exact_inline` holds for each of the line's clusters, so the reading is set from where its base is and not from where the base is reported.
fn place_phonetic_jukugo(
    input: LineInput<'_>,
    line: &mut Line,
    exact_inline: &[WideOffset<Inline>],
    construct: RubyConstruct<'_>,
) -> Option<BlockExtent> {
    let LineInput {
        paragraph,
        style,
        context: line_context,
    } = input;
    let line_index = line_context.index;
    let RubyConstruct { construct, ruby } = construct;

    let line_start = cluster_index_at_or_after(paragraph, line.range.start);
    let line_end = cluster_index_at_or_after(paragraph, line.range.end);
    let plan = phonetic_jukugo_plan(
        LineContext {
            start: line_start,
            end: line_end,
            index: line_index,
        }
        .with_style(paragraph, style),
        ruby,
    )?;
    let first = plan.runs.first()?;
    let actual_start = line
        .clusters
        .iter()
        .zip(exact_inline.iter().copied())
        .find_map(|(placement, inline)| {
            (placement.origin == PlacementOrigin::Cluster(first.base.start)).then_some(inline)
        })?;
    let offset = WideOffset::<Inline>::from_wide(first.base_start).extent_to(actual_start);
    let mut attachment_extent = BlockExtent::zero();
    for run in &plan.runs {
        let mut inline = WideOffset::<Inline>::from_wide(run.annotation_start).advanced_by(offset);
        for cluster in ruby.annotation().clusters().iter().filter(|cluster| {
            let cluster = cluster.range();
            run.annotation.start <= cluster.start && cluster.end <= run.annotation.end
        }) {
            let size = cluster
                .size_override()
                .unwrap_or_else(|| ruby.annotation().size());
            line.attachments.push(Attachment {
                construct,
                base_range: run.base_source.clone(),
                range: cluster.range(),
                inline: inline.narrow(),
                block: attachment_block(paragraph, size),
                advance: cluster.advance(),
                size,
                writing_mode: paragraph.writing_mode,
                transform: annotation_transform(
                    paragraph.writing_mode,
                    cluster
                        .frame_override()
                        .unwrap_or_else(|| ruby.annotation().frame()),
                ),
                symbol: None,
            });
            attachment_extent = attachment_extent.max(size.block());
            inline = inline.advanced_by(WideExtent::from_extent(cluster.advance()));
        }
    }
    Some(attachment_extent)
}

pub(super) fn annotation_cluster_count(
    annotation: &crate::ShapedText,
    range: &Range<usize>,
) -> usize {
    annotation
        .clusters()
        .iter()
        .filter(|cluster| {
            let cluster = cluster.range();
            range.start <= cluster.start && cluster.end <= range.end
        })
        .count()
}

pub(super) const fn range_fits_line(range: &Range<usize>, line: &Line) -> bool {
    line.range.start <= range.start && range.end <= line.range.end
}

struct RubySpan<'a> {
    annotation: &'a crate::ShapedText,
    base_range: Range<usize>,
    annotation_range: Range<usize>,
    distribution: Option<GroupRubyDistribution>,
}

struct RubySpanContext<'a> {
    paragraph: &'a Paragraph,
    style: &'a Style,
    line: LineContext,
    exact_inline: &'a [WideOffset<Inline>],
    id: RubySpanId,
    overrides: Option<&'a RubyDistributionOverrides>,
}

struct RubySpanInput<'a> {
    context: &'a RubySpanContext<'a>,
    line: RubyLineView<'a>,
    span: &'a RubySpan<'a>,
}

struct RubySpanKey {
    id: RubySpanId,
    base_range: Range<usize>,
    annotation_range: Range<usize>,
    distribution: Option<GroupRubyDistribution>,
}

struct PlannedRubyCluster {
    exact_inline: WideOffset<Inline>,
    attachment: Attachment,
}

struct PlannedRubySpan {
    key: RubySpanKey,
    base_body: Option<RubyBodyInterval>,
    reading_hull: Option<RubyBodyInterval>,
    clusters: Vec<PlannedRubyCluster>,
    block_extent: BlockExtent,
    ruby_em: InlineExtent,
}

/// Set one span of a reading over its base characters, and answer the largest block size it placed.
///
/// The base is measured between the exact positions `exact_inline` holds for the line's clusters, so the reading is set against where its base is and not against where the base is reported.
fn place_ruby_span(
    line: &mut Line,
    context: &RubySpanContext<'_>,
    span: &RubySpan<'_>,
) -> Result<BlockExtent, crate::ComposeError> {
    let Some(plan) = plan_ruby_span(&RubySpanInput {
        context,
        line: RubyLineView::from_line(line, context.exact_inline),
        span,
    })?
    else {
        return Ok(BlockExtent::zero());
    };
    Ok(paint_ruby_span(line, plan))
}

fn paint_ruby_span(line: &mut Line, plan: PlannedRubySpan) -> BlockExtent {
    let block_extent = plan.block_extent;
    line.attachments
        .extend(plan.clusters.into_iter().map(|cluster| cluster.attachment));
    block_extent
}

fn plan_ruby_span(
    input: &RubySpanInput<'_>,
) -> Result<Option<PlannedRubySpan>, crate::ComposeError> {
    let RubySpanContext {
        paragraph, style, ..
    } = *input.context;
    let span = input.span;
    let materialized = empty_ruby_span(
        input.context,
        span,
        bounds_for_ruby_view(input.context, &input.line, &span.base_range)?,
    );
    let Some(base_body) = materialized.base_body else {
        return Ok(None);
    };
    let base_width = base_body.start.extent_to(base_body.end);
    let frozen = input
        .context
        .overrides
        .and_then(|plans| plans.get(input.context.id));
    let base_plan = match frozen {
        Some(RubySpanOverride::Group(plan)) => plan.clone(),
        Some(RubySpanOverride::Absolute(inline)) => {
            return Ok(Some(materialize_ruby_span(
                input,
                materialized,
                *inline,
                &[],
            )));
        },
        None => match materialized.key.distribution {
            Some(distribution) => base_distribution_plan_on_line(
                paragraph,
                style,
                &BaseDistributionOnLine {
                    base_range: &span.base_range,
                    annotation: span.annotation,
                    annotation_range: &span.annotation_range,
                    distribution,
                    line: &(input.context.line.start..input.context.line.end),
                },
            )?,
            None => None,
        },
    };
    let (inline, gaps) = if let Some(distribution) = base_plan {
        (
            base_body
                .start
                .retreated_by(WideExtent::from_wide(i64::from(distribution.leading))),
            Vec::new(),
        )
    } else {
        let reading = super::ruby::ruby_reading_plan(
            style,
            paragraph.writing_mode,
            super::ruby::RubyReading {
                text: span.annotation,
                range: &span.annotation_range,
                distribution: materialized.key.distribution,
            },
            base_width,
        )?;
        (base_body.start.advanced_by(reading.leading), reading.gaps)
    };
    Ok(Some(materialize_ruby_span(
        input,
        materialized,
        inline,
        &gaps,
    )))
}

fn empty_ruby_span(
    context: &RubySpanContext<'_>,
    span: &RubySpan<'_>,
    base_body: Option<RubyBodyInterval>,
) -> PlannedRubySpan {
    PlannedRubySpan {
        key: RubySpanKey {
            id: context.id,
            base_range: span.base_range.clone(),
            annotation_range: span.annotation_range.clone(),
            distribution: span.distribution,
        },
        base_body,
        reading_hull: None,
        clusters: Vec::new(),
        block_extent: BlockExtent::zero(),
        ruby_em: InlineExtent::zero(),
    }
}

fn materialize_ruby_span(
    input: &RubySpanInput<'_>,
    mut plan: PlannedRubySpan,
    mut inline: WideOffset<Inline>,
    gaps: &[i32],
) -> PlannedRubySpan {
    for (index, cluster) in input
        .span
        .annotation
        .clusters()
        .iter()
        .filter(|cluster| {
            let cluster = cluster.range();
            plan.key.annotation_range.start <= cluster.start
                && cluster.end <= plan.key.annotation_range.end
        })
        .enumerate()
    {
        let planned = plan_ruby_cluster(input, &plan.key, cluster, inline);
        inline = planned
            .exact_inline
            .advanced_by(WideExtent::from_extent(planned.attachment.advance));
        let interval = RubyBodyInterval {
            start: planned.exact_inline,
            end: inline,
        };
        plan.reading_hull = Some(
            plan.reading_hull
                .map_or(interval, |previous| previous.include(interval)),
        );
        plan.block_extent = plan.block_extent.max(planned.attachment.size.block());
        plan.ruby_em = plan.ruby_em.max(planned.attachment.size.inline());
        plan.clusters.push(planned);
        inline = inline.advanced_by(WideExtent::from_wide(i64::from(
            gaps.get(index).copied().unwrap_or(0_i32),
        )));
    }
    plan
}

fn plan_ruby_cluster(
    input: &RubySpanInput<'_>,
    key: &RubySpanKey,
    cluster: &crate::model::Cluster,
    inline: WideOffset<Inline>,
) -> PlannedRubyCluster {
    let paragraph = input.context.paragraph;
    let size = cluster
        .size_override()
        .unwrap_or_else(|| input.span.annotation.size());
    PlannedRubyCluster {
        exact_inline: inline,
        attachment: Attachment {
            construct: key.id.construct.get(),
            base_range: key.base_range.clone(),
            range: cluster.range(),
            inline: inline.narrow(),
            block: attachment_block(paragraph, size),
            advance: cluster.advance(),
            size,
            writing_mode: paragraph.writing_mode,
            transform: annotation_transform(
                paragraph.writing_mode,
                cluster
                    .frame_override()
                    .unwrap_or_else(|| input.span.annotation.frame()),
            ),
            symbol: None,
        },
    }
}

pub(super) fn proportional_shares(total: i64, weights: &[i32], remainder: Remainder) -> Vec<i32> {
    let weights: Vec<i64> = weights
        .iter()
        .map(|weight| i64::from((*weight).max(0_i32)))
        .collect();
    proportional_distribution(total, &weights, remainder, RemainderRule::FractionalShares)
        .into_iter()
        .map(clamp_i32)
        .collect()
}

/// Where an annotation cluster of `size` stands beside the body, as an offset from the line's block origin: just before the body's block-start edge.
const fn attachment_block(paragraph: &Paragraph, size: Size) -> BlockOffset {
    match paragraph.writing_mode {
        WritingMode::HorizontalTb => BlockOffset::zero().retreated_by(size.block()),
        WritingMode::VerticalRl => BlockOffset::zero().advanced_by(size.block()),
    }
}

/// The block position mirroring [`attachment_block`] to the opposite side of the line's own text extent, used by subscript placement, as an offset from the line's block origin.
///
/// `line.block_extent` is still the body's own extent here, as the placement loop left it, because the annotations' room is added to it only after every annotation is placed.
const fn mirrored_attachment_block(paragraph: &Paragraph, line: &Line) -> BlockOffset {
    match paragraph.writing_mode {
        WritingMode::HorizontalTb => BlockOffset::zero().advanced_by(line.block_extent),
        WritingMode::VerticalRl => BlockOffset::zero().retreated_by(line.block_extent),
    }
}

/// The exact inline extent of the placements a line set for the source bytes `range`: the first one's position, and the furthest any of them reaches.
///
/// `exact_inline` is the exact position of each of the line's clusters, so the extent is the one the base has and not one measured between clamped positions.
pub(super) fn bounds_for_range(
    line: &Line,
    exact_inline: &[WideOffset<Inline>],
    range: &Range<usize>,
) -> Option<(WideOffset<Inline>, WideOffset<Inline>)> {
    let mut matching = line
        .clusters
        .iter()
        .zip(exact_inline.iter().copied())
        .filter(|(placement, _)| ranges_overlap(&placement.range, range));
    let (first, start) = matching.next()?;
    let mut end = placement_inline_end(first, start);
    for (placement, placement_start) in matching {
        end = end.max(placement_inline_end(placement, placement_start));
    }
    Some((start, end))
}

/// The exact inline extent of a ruby's base characters on the line, measured as [`bounds_for_range`] measures a base but to the end of each character's body.
fn bounds_for_ruby_view(
    context: &RubySpanContext<'_>,
    line: &RubyLineView<'_>,
    range: &Range<usize>,
) -> Result<Option<RubyBodyInterval>, crate::ComposeError> {
    let paragraph = context.paragraph;
    let mut matching = line
        .clusters
        .iter()
        .zip(line.exact_inline.iter().copied())
        .filter(|(placement, _)| ranges_overlap(&placement.range, range));
    let Some((first, mut start)) = matching.next() else {
        return Ok(None);
    };
    let body = ruby_body_context(
        paragraph,
        context.style,
        cluster_index_at_or_after(paragraph, range.start)
            ..cluster_index_at_or_after(paragraph, range.end),
        context.line.start..context.line.end,
    )?;
    let mut end = ruby_base_inline_end(&body, first, start)?;
    for (placement, placement_start) in matching {
        start = start.min(placement_start);
        end = end.max(ruby_base_inline_end(&body, placement, placement_start)?);
    }
    Ok(Some(RubyBodyInterval { start, end }))
}

/// Where the body of a ruby's base character that starts at the exact inline position `start` ends.
fn ruby_base_inline_end(
    context: &RubyBodyContext<'_>,
    placement: &ClusterPlacement,
    start: WideOffset<Inline>,
) -> Result<WideOffset<Inline>, crate::ComposeError> {
    let advance = match placement.origin {
        PlacementOrigin::Cluster(ordinal) => WideExtent::from_extent(context.body(ordinal)?),
        PlacementOrigin::Construct(_) => WideExtent::from_extent(placement.advance),
    };
    Ok(start.advanced_by(advance))
}

/// Where a placement that starts at the exact inline position `start` ends along the line: past its advance, or past its block size for a tate-chu-yoko member, which stands across the line.
pub(super) fn placement_inline_end(
    placement: &ClusterPlacement,
    start: WideOffset<Inline>,
) -> WideOffset<Inline> {
    start.advanced_by(placement_inline_extent(placement))
}

fn placement_inline_extent(placement: &ClusterPlacement) -> WideExtent<Inline> {
    if placement.transform == CoordinateTransform::TateChuYoko {
        WideExtent::from_extent(placement.size.block().turned())
    } else {
        WideExtent::from_extent(placement.advance)
    }
}

const fn ranges_overlap(left: &Range<usize>, right: &Range<usize>) -> bool {
    left.start < right.end && right.start < left.end
}

pub(super) fn clamp_i32(value: i64) -> i32 {
    crate::axis::narrow(value)
}
