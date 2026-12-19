---
date: 2026-09-15
status: accepted
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Choose region breaks from the caller's plan

## Context

A caller may want to partition composed lines among regions with different capacities.
JLReq gives no cost function for an arbitrary region plan.

## Decision

Use the extents, gaps, mandatory breaks, and region limit in `RegionPlan`.
Choose the lowest sum of squared unused space outside the last region and penalties for orphans, widows, and overflow.
Reject a region with excess content unless it holds one line.

## Alternatives

Taking the longest run that fits can force an avoidable widow in the following region.

## Consequences

The [region cost](../design/region-cost.md) is project policy.
One oversize line can still appear with `layout.region-overfull`.

## Confirmation

Compare the search with every valid partition of short runs in the [region tests](../../crates/jlreq-core/tests/region_flow.rs).
Revisit the cost function if a caller needs a different tradeoff between space and paragraph breaks.
