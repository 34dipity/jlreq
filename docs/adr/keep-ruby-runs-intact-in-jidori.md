---
date: 2026-12-14
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Keep ruby runs intact in jidori

## Context

[JLReq §3.7.3](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#jidori_processing) excludes unbreakable boundaries from jidori spacing.
[Figure 85](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#fig2_29) places the base of a group reading inside one unbreakable object.

## Decision

Exclude each ruby run's internal boundaries when distributing jidori space.
Keep the spacing that [§3.3.6](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#positioning_of_groupruby_with_respect_to_base_characters) assigns to balance the reading.
Apply the [existing trailing space rule](../decisions/jidori-room-and-solid-boundaries.md) when no eligible boundary remains.

## Alternatives

Table 2 alone permits space between adjacent simple ruby objects.
Applying the same test inside a group separates its base characters.

## Consequences

The planner must check run membership even when both characters share a class.
At a run boundary, the paragraph's break rules and any other spacing restrictions still apply.

## Confirmation

Set two full-width ideographs with one short group reading in three cells.
The second ideograph starts one cell after the first and the last cell stays empty.
Check both writing modes.
Revisit the decision if JLReq permits jidori spacing inside a ruby run.
