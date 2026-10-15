<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# ADR-0049: Effective prefix capacity for terminal Center tabs

- Status: proposed
- Date: 2026-10-15
- Extends [checked native scalar refinements](0048-checked-native-refinements-for-scalar-layout-models.md).

## Context

A justified line can lack expandable boundaries after its terminal Center tab while retaining legal boundaries before it.
The source `あ\tいうえ\tおX`, with Character alignment at 4000, Center alignment at 8000 and a mandatory break before `X`, ends at 8500 in a measure of 8999 when the planner discards every prefix boundary.
The actual allocator, tab resolver and body renderer reach 8999 with 1999 units after `う`, preserve its position at 4000 and retain both selected stops.
Expansion before an attained End or Center field can instead be absorbed by that field's changing tab advance.
Physical prefix spacing therefore does not always equal the movement of the terminal tab's incoming cursor.

## Decision

Keep prior hard expansion exclusions separate from the terminal Center response's preferred suffix region.
Prefer the existing minimum suffix response when the suffix has enough legal capacity.
Otherwise allocate the available suffix capacity and an effective prefix budget constrained by the floor response, legal site capacity and the aggregate strict-selector quota.
For incoming cursor `C` and selected stop `S`, the quota is at most `S-C-1`.
It applies to the entire prefix group across bounded and residual stages.
The prefix and suffix regions must be disjoint and remain inside every prior hard exclusion.

An effective prefix is confined to the field immediately preceding the terminal Center tab.
It starts after an attained Start tab, at an actually attained Character marker, or after a preceding field whose origin is already fixed at its tab floor.
With no preceding line tab, the field starts at the line origin.
An unresolved preceding tab has a fixed fallback advance and starts a new field.
A preceding attained End or Center target with positive gap supplies no linear prefix contract.
The qualification retains nonnegative natural origin, incoming cursor, prefix advances and ordinary reservations.
The pressure adapter validates nonnegative wide charges and reservations before observing a field.
Failure to qualify retains the existing response rather than rejecting an otherwise valid paragraph.

The collector exposes only a consumed unit's tail boundary and excludes the terminal boundary.
The existing Table 6 bounded stages, residual eligibility, weights and remainder rules distribute each group's budget.
Capacity is measured for initially zero adjustments; later bounded stages also participate in the existing residual pass.
The native measure bounds each admitted group's amount and prevents adjustment narrowing from discarding an assigned unit.
No padding, stop reselection, iterative search or rendering retry fills a shortfall.
Insufficient legal capacity leaves the line short.

## Assurance obligations

The [integer model](../../proofs/lean/Jlreq/CenterPrefix.lean) proves no overshoot, exact completion with sufficient combined capacity, strict shortfall with insufficient capacity, the strict selector margin and native arithmetic ranges.
It retains parity, the moving suffix target, prefix movement of the floor and both terminal exclusions through their sum.
The [native law module](../../crates/jlreq-core/src/pipeline/adjustment/expansion_plan/kani_laws.rs) imports the actual constructors, projections, floor response and allocation decision.
Its three-site allocation law has an explicit finite array bound and is not an induction over arbitrary arrays.
The earlier scalar refinements remain necessary to connect the Center arithmetic to ordered Rust placement helpers.

The actual observer's field qualification and transmission, arbitrary-length capacity folds, weighted allocation conservation, complete consumed-unit traversal and later joint-pressure changes retain separate source refinement obligations.
Native regressions exercise the production ordinary and joint paths in both writing modes, the strict-selector boundary, zero capacity, prior Character and Start anchors, attained End and Center absorption, and a preceding End field on its floor.
These regressions do not replace the outstanding refinements.
The design remains proposed while these obligations remain unfinished.

## Consequences

The planner can use a legal preceding field without treating every earlier boundary as equally effective.
The prefix quota prevents multiple sites or allocation stages from changing the selected stop.
Earlier fields outside the qualified region need a compositional response proof before their capacity can participate.
Any observer, allocator, arithmetic model or source helper change invalidates its corresponding receipt.
