---
date: 2026-12-15
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->


# Turn body lines before a spanning heading

## Context

[JLReq §4.1.11](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_column_spanning_heading) turns preceding text before a heading that crosses columns.
Figures 227 through 232 distinguish the starting column from the column where the heading occurs.

## Decision

Pair the block reservation with an explicit column count.
Include the interior column gaps in the heading measure.
Start a partial span one column earlier before the midpoint.
At the midpoint keep the current column, following the strict comparison in the Japanese example.
Move the start back as far as needed to fit the page.

Divide preceding body lines across the covered columns.
Round the line count up and leave the shortage at the end.
Keep fixed objects in place.
Reserve the heading across all covered columns during search.
Leave room for body text.
At the foot, try a later column for a partial span and a fresh page for a full span.

## Alternatives

Drawing over completed columns can hide text.

## Consequences

Column order can differ from source order.

## Confirmation

Check both axes, uneven divisions, both sides of the midpoint, and the last legal column.
