// SPDX-FileCopyrightText: 2026 jlreq contributors
//
// SPDX-License-Identifier: MIT OR Apache-2.0

use alloc::{collections::BTreeMap, vec, vec::Vec};
use core::ops::Range;

use crate::axis::{Inline, InlineExtent, InlineOffset, WideExtent, WideOffset};
use crate::paragraph::{Paragraph, TabAlignment};
use crate::style::{Remainder, Style};

use super::adjustment::{
    JidoriNatural, effective_cluster_body_advance, jidori_plan_from_natural,
    ordinary_cluster_advance_on_line, parallel_unit_containing,
};
use super::composition::{
    JidoriPlan, LineBodyInput, LineContext, RenderedLineBody, render_line_body,
};
use super::placement::{
    LineTabInputs, PlacedBody, break_is_legal, clamp_i32, is_line_tab_sign, line_head_indent,
    resolve_line_tabs_from_origin,
};
use super::ruby::ruby_line_leading_separation;
use super::search::jidori_cluster_range;
use crate::trace::Trace;

#[cfg(kani)]
mod kani_laws;

pub(super) struct PlannedLine {
    pub(super) advances: Vec<InlineExtent>,
    pub(super) reservations: Vec<InlineExtent>,
    pub(super) runs: Vec<JidoriPlan>,
}

pub(super) struct NaturalLineSource<'a> {
    pub(super) line: LineContext,
    pub(super) base_advances: &'a [InlineExtent],
}

pub(super) struct ConsumedSpanGeometry<'a> {
    pub(super) source: &'a Range<usize>,
    pub(super) line: &'a Range<usize>,
    pub(super) owner: &'a Range<usize>,
    pub(super) selected_start: WideOffset<Inline>,
    pub(super) owner_start: WideOffset<Inline>,
    pub(super) advance: InlineExtent,
    pub(super) pressure: WideExtent<Inline>,
}

pub(super) fn consumed_span_extent(
    geometry: &ConsumedSpanGeometry<'_>,
) -> Result<WideExtent<Inline>, crate::ComposeError> {
    let invalid = || crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid);
    let last = geometry.source.end.checked_sub(1).ok_or_else(invalid)?;
    if geometry.source.is_empty()
        || geometry.source.start < geometry.line.start
        || geometry.source.end > geometry.line.end
        || geometry.owner.start < geometry.line.start
        || geometry.owner.end > geometry.line.end
        || !geometry.owner.contains(&last)
        || geometry.pressure < WideExtent::zero()
    {
        return Err(invalid());
    }
    let end = geometry
        .owner_start
        .advanced_by(WideExtent::from_extent(geometry.advance))
        .advanced_by(geometry.pressure);
    Ok(geometry.selected_start.extent_to(end))
}

fn render_natural_source_body(
    paragraph: &Paragraph,
    style: &Style,
    source: &NaturalLineSource<'_>,
) -> Result<RenderedLineBody, crate::ComposeError> {
    if source.line.start.checked_add(source.base_advances.len()) != Some(source.line.end) {
        return Err(crate::ComposeError::invariant(
            crate::InvariantId::ClusterSourceInvalid,
        ));
    }
    let advances: Vec<_> = source
        .base_advances
        .iter()
        .copied()
        .map(InlineExtent::units)
        .collect();
    render_line_body(
        &LineBodyInput {
            paragraph,
            style,
            context: source.line,
            advances: &advances,
            adjustments: &[],
            initial_origin: WideOffset::zero(),
        },
        &mut Trace::off(),
    )
}

pub(super) fn natural_line_extent(
    paragraph: &Paragraph,
    style: &Style,
    source: &NaturalLineSource<'_>,
    range: &Range<usize>,
) -> Result<WideExtent<Inline>, crate::ComposeError> {
    let body = render_natural_source_body(paragraph, style, source)?;
    natural_extent_from_body(paragraph, source, &body.placed, range)
}

fn natural_extent_from_body(
    paragraph: &Paragraph,
    source: &NaturalLineSource<'_>,
    body: &PlacedBody,
    range: &Range<usize>,
) -> Result<WideExtent<Inline>, crate::ComposeError> {
    let invalid = || crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid);
    let line = source.line.start..source.line.end;
    let last = range.end.checked_sub(1).ok_or_else(invalid)?;
    let unit = parallel_unit_containing(paragraph, last, &line)?;
    let owner = match &unit {
        Some(unit) => unit.range().clone(),
        None => last..last.checked_add(1).ok_or_else(invalid)?,
    };
    let selected_start = body.source_inline(range.start).ok_or_else(invalid)?;
    let owner_start = body.source_inline(owner.start).ok_or_else(invalid)?;
    let local = owner.start.checked_sub(line.start).ok_or_else(invalid)?;
    let advance = if unit.is_none() && !is_line_tab_sign(paragraph, last) {
        InlineExtent::from_units(effective_cluster_body_advance(paragraph, last))
    } else {
        source
            .base_advances
            .get(local)
            .copied()
            .ok_or_else(invalid)?
    };
    consumed_span_extent(&ConsumedSpanGeometry {
        source: range,
        line: &line,
        owner: &owner,
        selected_start,
        owner_start,
        advance,
        pressure: WideExtent::zero(),
    })
}

pub(super) enum JidoriPreparation<'a> {
    Ready(PlannedLine),
    Tabs(PreparedJidoriTabs<'a>),
}

pub(super) struct PreparedJidoriTabs<'a> {
    context: JidoriLine<'a>,
    prepared: PreparedLine,
}

struct JidoriLine<'a> {
    paragraph: &'a Paragraph,
    style: &'a Style,
    line: LineContext,
    base_advances: &'a [InlineExtent],
}

struct PreparedLine {
    planned: PlannedLine,
    tabbed: Vec<(Range<usize>, u16)>,
}

type UnitDemands = BTreeMap<ConsumedExtraSlots, WideExtent<Inline>>;

struct FrozenUntabbedLine {
    body: RenderedLineBody,
    demands: UnitDemands,
}

struct UnitDemand {
    slots: ConsumedExtraSlots,
    required: WideExtent<Inline>,
}

struct UnitDemandJoin {
    total: WideExtent<Inline>,
    additional: WideExtent<Inline>,
}

#[derive(Clone, Copy)]
struct RunReservation<'a> {
    adjusted: &'a super::placement::ResolvedTabs,
    target: WideExtent<Inline>,
    extent: WideExtent<Inline>,
}

struct RunTab {
    local: usize,
    field: Range<usize>,
}

struct ReservationSlots {
    charge: usize,
    meaning: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct ConsumedExtraSlots {
    charge: usize,
    meaning: Option<usize>,
}

fn consumed_extra_slots(
    member: usize,
    line: &Range<usize>,
    consumed: Option<&Range<usize>>,
) -> Result<ConsumedExtraSlots, crate::ComposeError> {
    let slots = reservation_slots(member, line, consumed)?;
    let meaning = match consumed {
        Some(unit) => Some(
            unit.end
                .checked_sub(1)
                .and_then(|last| last.checked_sub(line.start))
                .ok_or_else(|| {
                    crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid)
                })?,
        ),
        None => None,
    };
    Ok(ConsumedExtraSlots {
        charge: slots.charge,
        meaning,
    })
}

fn apply_consumed_extra(
    planned: &mut PlannedLine,
    slots: &ConsumedExtraSlots,
    added: InlineExtent,
) -> Result<(), crate::ComposeError> {
    let invalid = || crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid);
    let advance = planned.advances.get_mut(slots.charge).ok_or_else(invalid)?;
    let reservation = match slots.meaning {
        Some(meaning) => Some(planned.reservations.get_mut(meaning).ok_or_else(invalid)?),
        None => None,
    };
    *advance = advance.clamped_add(added);
    if let Some(reservation) = reservation {
        *reservation = reservation.clamped_add(added);
    }
    Ok(())
}

fn sum_unit_contribution(
    held: WideExtent<Inline>,
    added: InlineExtent,
) -> Result<WideExtent<Inline>, crate::ComposeError> {
    if held < WideExtent::zero() || added < InlineExtent::zero() {
        return Err(crate::ComposeError::invariant(
            crate::InvariantId::ClusterSourceInvalid,
        ));
    }
    Ok(held.clamped_add(WideExtent::from_extent(added)))
}

fn join_unit_demand(
    held: WideExtent<Inline>,
    required: WideExtent<Inline>,
) -> Result<UnitDemandJoin, crate::ComposeError> {
    if held < WideExtent::zero() || required < WideExtent::zero() {
        return Err(crate::ComposeError::invariant(
            crate::InvariantId::ClusterSourceInvalid,
        ));
    }
    let total = held.max(required);
    Ok(UnitDemandJoin {
        total,
        additional: total.clamped_sub(held),
    })
}

fn apply_shared_unit_demand(
    planned: &mut PlannedLine,
    held: &mut WideExtent<Inline>,
    demand: &UnitDemand,
) -> Result<(), crate::ComposeError> {
    let invalid = || crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid);
    let meaning = demand.slots.meaning.ok_or_else(invalid)?;
    if demand.slots.charge > meaning {
        return Err(invalid());
    }
    let joined = join_unit_demand(*held, demand.required)?;
    let advance = planned
        .advances
        .get_mut(demand.slots.charge)
        .ok_or_else(invalid)?;
    let reservation = planned.reservations.get_mut(meaning).ok_or_else(invalid)?;
    *advance = WideExtent::from_extent(*advance)
        .clamped_add(joined.additional)
        .narrow();
    *reservation = WideExtent::from_extent(*reservation)
        .clamped_add(joined.additional)
        .narrow();
    *held = joined.total;
    Ok(())
}

fn accumulate_unit_demand(
    demands: &mut UnitDemands,
    slots: ConsumedExtraSlots,
    added: InlineExtent,
) -> Result<(), crate::ComposeError> {
    let held = demands
        .get(&slots)
        .copied()
        .unwrap_or_else(WideExtent::zero);
    let total = sum_unit_contribution(held, added)?;
    demands.insert(slots, total);
    Ok(())
}

fn apply_frozen_demand(
    planned: &mut PlannedLine,
    demands: &mut UnitDemands,
    demand: &UnitDemand,
) -> Result<(), crate::ComposeError> {
    let mut held = demands
        .get(&demand.slots)
        .copied()
        .unwrap_or_else(WideExtent::zero);
    apply_shared_unit_demand(planned, &mut held, demand)?;
    demands.insert(demand.slots, held);
    Ok(())
}

fn reservation_slots(
    member: usize,
    line: &Range<usize>,
    consumed: Option<&Range<usize>>,
) -> Result<ReservationSlots, crate::ComposeError> {
    let invalid = || crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid);
    if member < line.start || member >= line.end {
        return Err(invalid());
    }
    let head = match consumed {
        Some(unit)
            if unit.start >= line.start
                && unit.start <= member
                && member < unit.end
                && unit.end <= line.end =>
        {
            unit.start
        },
        Some(_) => return Err(invalid()),
        None => member,
    };
    Ok(ReservationSlots {
        charge: head.checked_sub(line.start).ok_or_else(invalid)?,
        meaning: member.checked_sub(line.start).ok_or_else(invalid)?,
    })
}

fn member_slots(
    context: &JidoriLine<'_>,
    member: usize,
) -> Result<ReservationSlots, crate::ComposeError> {
    let line = context.line.start..context.line.end;
    let unit = parallel_unit_containing(context.paragraph, member, &line)?;
    reservation_slots(
        member,
        &line,
        unit.as_ref().map(super::adjustment::ParallelUnit::range),
    )
}

pub(super) fn plan_line(
    paragraph: &Paragraph,
    style: &Style,
    line: LineContext,
) -> Result<PlannedLine, crate::ComposeError> {
    let base_advances = (line.start..line.end)
        .map(|ordinal| {
            ordinary_cluster_advance_on_line(line.with_style(paragraph, style), ordinal)
                .map(InlineExtent::from_units)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let source = NaturalLineSource {
        line,
        base_advances: &base_advances,
    };
    let prepared = match prepare_line_from_inputs(paragraph, style, &source)? {
        JidoriPreparation::Ready(planned) => return Ok(planned),
        JidoriPreparation::Tabs(prepared) => prepared,
    };
    let origin =
        WideOffset::<Inline>::from_wide(i64::from(line_head_indent(paragraph, style, line)))
            .advanced_by(WideExtent::from_wide(i64::from(
                ruby_line_leading_separation(line.with_style(paragraph, style))?,
            )));
    plan_line_from_inputs(prepared, origin)
}

pub(super) fn prepare_line_from_inputs<'a>(
    paragraph: &'a Paragraph,
    style: &'a Style,
    source: &NaturalLineSource<'a>,
) -> Result<JidoriPreparation<'a>, crate::ComposeError> {
    let context = JidoriLine {
        paragraph,
        style,
        line: source.line,
        base_advances: source.base_advances,
    };
    let prepared = prepare_line(&context)?;
    if prepared.tabbed.is_empty() {
        Ok(JidoriPreparation::Ready(prepared.planned))
    } else {
        Ok(JidoriPreparation::Tabs(PreparedJidoriTabs {
            context,
            prepared,
        }))
    }
}

pub(super) fn plan_line_from_inputs(
    tabs: PreparedJidoriTabs<'_>,
    origin: WideOffset<Inline>,
) -> Result<PlannedLine, crate::ComposeError> {
    finish_line(&tabs.context, tabs.prepared, origin)
}

fn prepare_line(context: &JidoriLine<'_>) -> Result<PreparedLine, crate::ComposeError> {
    let JidoriLine {
        paragraph,
        style,
        line,
        base_advances,
    } = *context;
    if line.start.checked_add(base_advances.len()) != Some(line.end)
        || line.end > paragraph.text.clusters().len()
    {
        return Err(crate::ComposeError::invariant(
            crate::InvariantId::ClusterSourceInvalid,
        ));
    }
    let mut result = PlannedLine {
        advances: base_advances.to_vec(),
        reservations: vec![InlineExtent::zero(); (line.start..line.end).len()],
        runs: Vec::new(),
    };
    let mut tabbed = Vec::new();
    let natural_source = NaturalLineSource {
        line,
        base_advances,
    };
    let mut frozen = None;
    for ordinal in line.start..line.end {
        let Some((range, cells)) = jidori_cluster_range(paragraph, ordinal) else {
            continue;
        };
        if ordinal != range.start || range.end > line.end {
            continue;
        }
        if run_has_tab_sign(paragraph, &range) {
            tabbed.push((range, cells));
        } else {
            if frozen.is_none() {
                frozen = Some(FrozenUntabbedLine {
                    body: render_natural_source_body(paragraph, style, &natural_source)?,
                    demands: UnitDemands::new(),
                });
            }
            let frozen = frozen.as_mut().ok_or_else(|| {
                crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid)
            })?;
            let natural =
                natural_extent_from_body(paragraph, &natural_source, &frozen.body.placed, &range)?;
            let plan = jidori_plan_from_natural(
                paragraph,
                style,
                range,
                &JidoriNatural { cells, natural },
            );
            add_frozen_plan(context, &mut result, &mut frozen.demands, &plan)?;
            result.runs.push(plan);
        }
    }
    Ok(PreparedLine {
        planned: result,
        tabbed,
    })
}

fn finish_line(
    context: &JidoriLine<'_>,
    prepared: PreparedLine,
    origin: WideOffset<Inline>,
) -> Result<PlannedLine, crate::ComposeError> {
    let PreparedLine {
        planned: mut result,
        tabbed,
    } = prepared;
    let mut plans = Vec::new();
    for (range, cells) in tabbed {
        let natural = resolve_tabs(context, &result, origin)?;
        let plan = plan_tabbed_run(context, &natural, range, cells)?;
        let target = WideExtent::from_wide(
            i64::from(context.paragraph.text.size().inline_units())
                .checked_mul(i64::from(cells))
                .unwrap_or(0)
                .max(plan.natural),
        );
        add_plan(context, &mut result, &plan)?;
        plans.push((plan, target));
        restore_run_floors(context, &mut result, &mut plans, origin)?;
    }
    result.runs.extend(plans.into_iter().map(|(plan, _)| plan));
    Ok(result)
}

fn resolve_tabs(
    context: &JidoriLine<'_>,
    planned: &PlannedLine,
    origin: WideOffset<Inline>,
) -> Result<super::placement::ResolvedTabs, crate::ComposeError> {
    resolve_line_tabs_from_origin(
        context.paragraph,
        context.line,
        &LineTabInputs {
            style: context.style,
            advances: &planned.advances,
            reservations: &planned.reservations,
            adjustments: &[],
            origin,
        },
    )
}

fn restore_run_floors(
    context: &JidoriLine<'_>,
    planned: &mut PlannedLine,
    plans: &mut [(JidoriPlan, WideExtent<Inline>)],
    origin: WideOffset<Inline>,
) -> Result<(), crate::ComposeError> {
    for (earlier, floor) in plans {
        let adjusted = resolve_tabs(context, planned, origin)?;
        let extent = run_extent(context, &earlier.range, &adjusted.advances)?;
        if extent < *floor {
            reserve_tail(
                context,
                planned,
                earlier,
                RunReservation {
                    adjusted: &adjusted,
                    target: *floor,
                    extent,
                },
            )?;
        }
    }
    Ok(())
}

fn run_has_tab_sign(paragraph: &Paragraph, range: &Range<usize>) -> bool {
    range
        .clone()
        .any(|member| is_line_tab_sign(paragraph, member))
}

fn add_plan(
    context: &JidoriLine<'_>,
    planned: &mut PlannedLine,
    plan: &JidoriPlan,
) -> Result<(), crate::ComposeError> {
    for member in plan.range.clone() {
        if !jidori_cluster_range(context.paragraph, member)
            .is_some_and(|(range, _)| range == plan.range)
        {
            continue;
        }
        let line = context.line.start..context.line.end;
        let unit = parallel_unit_containing(
            context.paragraph,
            member,
            &(context.line.start..context.line.end),
        )?;
        let slots = consumed_extra_slots(
            member,
            &line,
            unit.as_ref().map(super::adjustment::ParallelUnit::range),
        )?;
        apply_consumed_extra(
            planned,
            &slots,
            InlineExtent::from_units(plan.extra_after(member)),
        )?;
    }
    Ok(())
}

fn add_frozen_plan(
    context: &JidoriLine<'_>,
    planned: &mut PlannedLine,
    held: &mut UnitDemands,
    plan: &JidoriPlan,
) -> Result<(), crate::ComposeError> {
    let line = context.line.start..context.line.end;
    let mut demands = UnitDemands::new();
    for member in plan.range.clone() {
        if !jidori_cluster_range(context.paragraph, member)
            .is_some_and(|(range, _)| range == plan.range)
        {
            continue;
        }
        let unit = parallel_unit_containing(context.paragraph, member, &line)?;
        let slots = consumed_extra_slots(
            member,
            &line,
            unit.as_ref().map(super::adjustment::ParallelUnit::range),
        )?;
        let added = InlineExtent::from_units(plan.extra_after(member));
        if unit.is_some() {
            accumulate_unit_demand(&mut demands, slots, added)?;
        } else {
            apply_consumed_extra(planned, &slots, added)?;
        }
    }
    for (slots, required) in demands {
        apply_frozen_demand(planned, held, &UnitDemand { slots, required })?;
    }
    Ok(())
}

fn run_extent(
    context: &JidoriLine<'_>,
    range: &Range<usize>,
    advances: &[InlineExtent],
) -> Result<WideExtent<Inline>, crate::ComposeError> {
    let JidoriLine {
        paragraph, line, ..
    } = *context;
    let end = range
        .clone()
        .try_fold(WideOffset::<Inline>::zero(), |cursor, member| {
            let mut advance = member
                .checked_sub(line.start)
                .and_then(|local| advances.get(local))
                .copied()
                .unwrap_or_else(InlineExtent::zero);
            if member.checked_add(1) == Some(range.end)
                && !is_line_tab_sign(paragraph, member)
                && parallel_unit_containing(paragraph, member, &(line.start..line.end))?.is_none()
            {
                advance = terminal_member_advance(
                    advance,
                    baseline_member(context, member)?,
                    InlineExtent::from_units(effective_cluster_body_advance(paragraph, member)),
                );
            }
            Ok::<_, crate::ComposeError>(cursor.advanced_by(WideExtent::from_extent(advance)))
        })?;
    Ok(WideOffset::zero().extent_to(end))
}

fn baseline_member(
    context: &JidoriLine<'_>,
    member: usize,
) -> Result<InlineExtent, crate::ComposeError> {
    member
        .checked_sub(context.line.start)
        .and_then(|local| context.base_advances.get(local))
        .copied()
        .ok_or_else(|| crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid))
}

pub(super) const fn terminal_member_advance(
    current: InlineExtent,
    baseline: InlineExtent,
    body: InlineExtent,
) -> InlineExtent {
    let outer = InlineOffset::zero()
        .advanced_by(body)
        .extent_to(InlineOffset::zero().advanced_by(baseline));
    InlineOffset::zero().extent_to(
        InlineOffset::zero()
            .advanced_by(current)
            .retreated_by(outer),
    )
}

fn plan_tabbed_run(
    context: &JidoriLine<'_>,
    natural_line: &super::placement::ResolvedTabs,
    range: Range<usize>,
    cells: u16,
) -> Result<JidoriPlan, crate::ComposeError> {
    let JidoriLine {
        paragraph, style, ..
    } = *context;
    let natural = run_extent(context, &range, &natural_line.advances)?.units();
    let target = i64::from(paragraph.text.size().inline_units())
        .checked_mul(i64::from(cells))
        .unwrap_or(0);
    let surplus = WideOffset::<Inline>::from_wide(natural)
        .extent_to(WideOffset::from_wide(target))
        .max(WideExtent::zero())
        .units();
    let mut plan = JidoriPlan {
        extra_after: vec![0_i32; range.len()],
        range,
        opened: 0,
        natural,
    };
    if surplus == 0 {
        return Ok(plan);
    }
    let eligible = tabbed_run_boundaries(context, &plan.range)?;
    plan.opened = eligible.len();
    let divisor = match i64::try_from(eligible.len()) {
        Ok(value) => value.max(1),
        Err(_) => return Ok(plan),
    };
    let remainder = match usize::try_from(surplus.checked_rem(divisor).unwrap_or(0)) {
        Ok(value) => value,
        Err(_) => return Ok(plan),
    };
    for (position, member) in eligible.iter().enumerate() {
        let receives = match style.remainder() {
            Remainder::Leading => position < remainder,
            Remainder::Trailing => eligible
                .len()
                .checked_sub(position)
                .and_then(|remaining| remaining.checked_sub(1))
                .is_some_and(|remaining| remaining < remainder),
        };
        if let Some(extra) = member
            .checked_sub(plan.range.start)
            .and_then(|local| plan.extra_after.get_mut(local))
        {
            *extra = clamp_i32(
                surplus
                    .checked_div(divisor)
                    .unwrap_or(0)
                    .checked_add(i64::from(receives))
                    .unwrap_or(0),
            );
        }
    }
    Ok(plan)
}

fn tabbed_run_boundaries(
    context: &JidoriLine<'_>,
    range: &Range<usize>,
) -> Result<Vec<usize>, crate::ComposeError> {
    let mut eligible = Vec::new();
    for before in range.clone() {
        let Some(after) = before.checked_add(1) else {
            continue;
        };
        let left_tab = is_line_tab_sign(context.paragraph, before);
        let right_tab = is_line_tab_sign(context.paragraph, after);
        let candidate = after < range.end && !left_tab && !right_tab;
        let consumed_end = if candidate {
            parallel_unit_containing(
                context.paragraph,
                before,
                &(context.line.start..context.line.end),
            )?
            .map(|unit| unit.range().end)
        } else {
            None
        };
        let legal = candidate
            && context
                .paragraph
                .text
                .clusters()
                .get(before)
                .is_some_and(|cluster| {
                    break_is_legal(context.paragraph, context.style, cluster.range().end)
                });
        if usable_tabbed_boundary(
            after,
            range.end,
            consumed_end,
            TabBoundaryFlags {
                left_tab,
                right_tab,
                legal,
            },
        ) {
            eligible.push(before);
        }
    }
    Ok(eligible)
}

#[derive(Clone, Copy)]
struct TabBoundaryFlags {
    left_tab: bool,
    right_tab: bool,
    legal: bool,
}

fn usable_tabbed_boundary(
    after: usize,
    run_end: usize,
    consumed_end: Option<usize>,
    flags: TabBoundaryFlags,
) -> bool {
    after < run_end
        && !flags.left_tab
        && !flags.right_tab
        && consumed_end.is_none_or(|end| after >= end)
        && flags.legal
}

fn reserve_tail(
    context: &JidoriLine<'_>,
    planned: &mut PlannedLine,
    plan: &mut JidoriPlan,
    reservation: RunReservation<'_>,
) -> Result<(), crate::ComposeError> {
    let JidoriLine {
        paragraph, line, ..
    } = *context;
    let RunReservation {
        adjusted,
        target,
        extent,
    } = reservation;
    let Some(last) = plan.range.end.checked_sub(1) else {
        return Ok(());
    };
    let Some(tab) = last_tab(context, &plan.range) else {
        return Ok(());
    };
    let influence = tail_influence(paragraph, &plan.range, &tab, adjusted);
    let tab_total = adjusted
        .advances
        .get(tab.local)
        .copied()
        .unwrap_or_else(InlineExtent::zero);
    let reserved = planned
        .reservations
        .get(tab.local)
        .copied()
        .unwrap_or_else(InlineExtent::zero);
    let tab_advance = InlineOffset::zero()
        .advanced_by(reserved)
        .extent_to(InlineOffset::zero().advanced_by(tab_total))
        .units();
    let field_end_position = tab
        .field
        .fold(WideOffset::<Inline>::zero(), |cursor, member| {
            cursor.advanced_by(WideExtent::from_extent(
                member
                    .checked_sub(line.start)
                    .and_then(|local| planned.advances.get(local))
                    .copied()
                    .unwrap_or_else(InlineExtent::zero),
            ))
        });
    let field = WideOffset::zero().extent_to(field_end_position).units();
    let shortfall_extent = WideOffset::zero()
        .advanced_by(extent)
        .extent_to(WideOffset::zero().advanced_by(target));
    let Ok(shortfall) = u64::try_from(shortfall_extent.units()) else {
        return Ok(());
    };
    let Ok(gap) = u64::try_from(tab_advance) else {
        return Ok(());
    };
    let added = InlineExtent::from_units(
        match i32::try_from(tail_reservation(
            TailEquation {
                shortfall,
                gap,
                odd_field: field & 1 != 0,
            },
            influence,
        )) {
            Ok(value) => value,
            Err(_) => i32::MAX,
        },
    );
    let slots = member_slots(context, last)?;
    apply_tail_reservation(planned, plan, &slots, added)
}

fn apply_tail_reservation(
    planned: &mut PlannedLine,
    plan: &mut JidoriPlan,
    slots: &ReservationSlots,
    added: InlineExtent,
) -> Result<(), crate::ComposeError> {
    apply_consumed_extra(
        planned,
        &ConsumedExtraSlots {
            charge: slots.charge,
            meaning: Some(slots.meaning),
        },
        added,
    )?;
    if let Some(extra) = plan.extra_after.last_mut() {
        *extra = InlineExtent::from_units(*extra).clamped_add(added).units();
    }
    Ok(())
}

fn last_tab(context: &JidoriLine<'_>, range: &Range<usize>) -> Option<RunTab> {
    let sign = range
        .clone()
        .rev()
        .find(|member| is_line_tab_sign(context.paragraph, *member))?;
    let local = sign.checked_sub(context.line.start)?;
    let start = sign.checked_add(1)?;
    let end = (start..context.line.end)
        .find(|member| is_line_tab_sign(context.paragraph, *member))
        .unwrap_or(context.line.end);
    Some(RunTab {
        local,
        field: start..end,
    })
}

fn tail_influence(
    paragraph: &Paragraph,
    range: &Range<usize>,
    tab: &RunTab,
    adjusted: &super::placement::ResolvedTabs,
) -> TailInfluence {
    let stop = adjusted
        .stops
        .get(tab.local)
        .copied()
        .flatten()
        .and_then(|index| paragraph.tab_stops.get(index));
    if range.end == tab.field.start && stop.is_some() {
        return TailInfluence::Whole;
    }
    if tab.field.end <= range.end {
        return TailInfluence::Outside;
    }
    stop.map_or(TailInfluence::Outside, |stop| match stop.alignment() {
        TabAlignment::Start => TailInfluence::Outside,
        TabAlignment::End => TailInfluence::Whole,
        TabAlignment::Center => TailInfluence::Half,
        TabAlignment::Character(character) => {
            let marker = tab.field.clone().find(|member| {
                paragraph
                    .text
                    .clusters()
                    .get(*member)
                    .is_some_and(|cluster| {
                        paragraph
                            .text
                            .source()
                            .get(cluster.range())
                            .is_some_and(|source| source.contains(character))
                    })
            });
            if marker.is_some_and(|member| member < range.end) {
                TailInfluence::Outside
            } else {
                TailInfluence::Whole
            }
        },
    })
}

#[derive(Clone, Copy)]
pub(super) enum TailInfluence {
    Outside,
    Whole,
    Half,
}

#[derive(Clone, Copy)]
pub(super) struct TailEquation {
    pub(super) shortfall: u64,
    pub(super) gap: u64,
    pub(super) odd_field: bool,
}

const CENTER_RESERVATION_SCALE: u128 = 2;

pub(super) fn tail_reservation(equation: TailEquation, influence: TailInfluence) -> u128 {
    let TailEquation {
        shortfall,
        gap,
        odd_field,
    } = equation;
    let deficit = u128::from(shortfall);
    if shortfall == 0 {
        return 0;
    }
    let to_floor = deficit.checked_add(u128::from(gap)).unwrap_or(0);
    match influence {
        TailInfluence::Outside => deficit,
        TailInfluence::Whole => to_floor,
        TailInfluence::Half => to_floor.min(
            deficit
                .checked_mul(CENTER_RESERVATION_SCALE)
                .and_then(|doubled| doubled.checked_add(u128::from(odd_field)))
                .unwrap_or(0),
        ),
    }
}

#[cfg(test)]
mod input_tests {
    use alloc::{format, string::String};

    use super::{
        JidoriPreparation, NaturalLineSource, plan_line_from_inputs, prepare_line_from_inputs,
    };
    use crate::axis::{InlineExtent, WideOffset};
    use crate::construct::Construct;
    use crate::model::{Cluster, Frame, ShapedText, Size};
    use crate::paragraph::{Paragraph, TabAlignment, TabStop};
    use crate::pipeline::composition::LineContext;
    use crate::style::Style;

    const SOURCE: &str = "\ta";
    const EM: i32 = 1_000;
    const STOP: InlineExtent = InlineExtent::from_units(4_000);
    const OUTSIDE_SPACE: InlineExtent = InlineExtent::from_units(500);
    const BASE: [InlineExtent; SOURCE.len()] =
        [InlineExtent::from_units(10), InlineExtent::from_units(EM)];

    #[derive(Debug)]
    enum InputFixtureError {
        Input(crate::InputError),
        Compose(crate::ComposeError),
        Unexpected(&'static str),
        Difference { actual: String, expected: String },
    }

    impl core::fmt::Display for InputFixtureError {
        fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            match self {
                Self::Input(error) => error.fmt(formatter),
                Self::Compose(error) => error.fmt(formatter),
                Self::Unexpected(message) => formatter.write_str(message),
                Self::Difference { actual, expected } => {
                    write!(formatter, "actual {actual}, expected {expected}")
                },
            }
        }
    }

    impl From<crate::InputError> for InputFixtureError {
        fn from(error: crate::InputError) -> Self {
            Self::Input(error)
        }
    }

    impl From<crate::ComposeError> for InputFixtureError {
        fn from(error: crate::ComposeError) -> Self {
            Self::Compose(error)
        }
    }

    fn equal<T: core::fmt::Debug + PartialEq + ?Sized>(
        actual: &T,
        expected: &T,
    ) -> Result<(), InputFixtureError> {
        if actual == expected {
            Ok(())
        } else {
            Err(InputFixtureError::Difference {
                actual: format!("{actual:?}"),
                expected: format!("{expected:?}"),
            })
        }
    }

    fn paragraph(jidori: bool) -> Result<Paragraph, crate::InputError> {
        let text = ShapedText::new(
            SOURCE,
            Size::square(EM)?,
            Frame::Proportional,
            BASE.iter()
                .enumerate()
                .zip(1..=SOURCE.len())
                .map(|((start, advance), end)| Cluster::new(start..end, *advance)),
        )?;
        Paragraph::builder(text, STOP.clamped_add(STOP))
            .constructs(jidori.then(|| Construct::jidori(0..SOURCE.len(), 1)))
            .tab_stops([TabStop::new(STOP, TabAlignment::Start)?])
            .build()
    }

    const fn line() -> LineContext {
        LineContext {
            start: 0,
            end: SOURCE.len(),
            index: 0,
        }
    }

    #[test]
    fn explicit_baseline_refuses_missing_extra_and_out_of_source_members()
    -> Result<(), InputFixtureError> {
        let paragraph = paragraph(true)?;
        let style = Style::default();
        let [tab, body] = BASE;
        let short = [tab];
        let extra = [tab, body, body];
        for source in [
            NaturalLineSource {
                line: line(),
                base_advances: &short,
            },
            NaturalLineSource {
                line: line(),
                base_advances: &extra,
            },
            NaturalLineSource {
                line: LineContext {
                    start: SOURCE.len(),
                    end: SOURCE.len() + BASE.len(),
                    index: 0,
                },
                base_advances: &BASE,
            },
        ] {
            match prepare_line_from_inputs(&paragraph, &style, &source) {
                Ok(_) => {
                    return Err(InputFixtureError::Unexpected(
                        "invalid baseline was admitted",
                    ));
                },
                Err(error) => equal(
                    &error,
                    &crate::ComposeError::invariant(crate::InvariantId::ClusterSourceInvalid),
                )?,
            }
        }
        Ok(())
    }

    #[test]
    fn preparation_without_a_tabbed_run_finishes_without_an_origin() -> Result<(), InputFixtureError>
    {
        let paragraph = paragraph(false)?;
        let style = Style::default();
        let [tab, body] = BASE;
        let supplied = [body, tab];
        let source = NaturalLineSource {
            line: line(),
            base_advances: &supplied,
        };
        match prepare_line_from_inputs(&paragraph, &style, &source)? {
            JidoriPreparation::Ready(planned) => {
                equal(planned.advances.as_slice(), supplied.as_slice())?;
                equal(&planned.runs.len(), &0)
            },
            JidoriPreparation::Tabs(_) => Err(InputFixtureError::Unexpected(
                "a plain line required an origin",
            )),
        }
    }

    #[test]
    fn tabbed_natural_floor_consumes_the_supplied_origin_once() -> Result<(), InputFixtureError> {
        let paragraph = paragraph(true)?;
        let style = Style::default();
        let [tab, body] = BASE;
        for supplied in [BASE, [tab, body.clamped_add(OUTSIDE_SPACE)]] {
            let source = NaturalLineSource {
                line: line(),
                base_advances: &supplied,
            };
            for origin in [WideOffset::zero(), WideOffset::from_wide(i64::from(EM))] {
                let tabs = match prepare_line_from_inputs(&paragraph, &style, &source)? {
                    JidoriPreparation::Ready(_) => {
                        return Err(InputFixtureError::Unexpected(
                            "the tabbed run skipped origin resolution",
                        ));
                    },
                    JidoriPreparation::Tabs(tabs) => tabs,
                };
                let planned = plan_line_from_inputs(tabs, origin)?;
                let [run] = planned.runs.as_slice() else {
                    return Err(InputFixtureError::Unexpected(
                        "the tabbed plan must retain its one run",
                    ));
                };
                let expected = origin.extent_to(WideOffset::from_wide(i64::from(
                    STOP.clamped_add(body).units(),
                )));
                equal(&run.natural, &expected.units())?;
                equal(planned.advances.as_slice(), supplied.as_slice())?;
            }
        }
        Ok(())
    }
}
