---
date: 2026-12-15
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->


# Keep reference lines during illustration placement

## Context

The [relative positioning rule](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#basic_ideas_about_illustration_positioning_in_JISX4051) compares the two parts of an illustration before its anchor moves.
Fitting a line beside a second illustration can change the anchor line.

## Decision

Track movable lines and reserved slots during [line search](choose-line-and-column-breaks-together.md).
Measure the overflow after reserving notes and active wrapping space.
Place a fitting illustration after the occupied band.
At the [weighted boundary](keep-overflowing-illustrations-at-the-weighted-boundary.md), shift overlapping ordinary lines together.
Keep headings, attached objects, and lines with different measures fixed.
Reserve the following column when displacement would cross a fixed element.
Fill preceding free slots with later text.
Report the original anchor and physical position.

## Alternatives

Placing every illustration after pagination can overlap a table or footnote.
Closing a column on overflow wastes the remaining text area.

## Consequences

Track movable lines only while an illustration could need them.

## Confirmation

Compare both sides of the weight threshold across pages and columns.
Combine both illustration methods with tables, notes, and headings.
