---
date: 2026-12-15
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->


# Share line space with the following paragraph

## Context

[Run-in headings](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_runin_heading) share one line with body text, even at a column foot.
[Cut-in headings](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_cutin_heading) occupy the start of two or three lines in one column.

## Decision

Keep the measured heading and its following paragraph separate in source order.
Reserve the inline start during [page search](choose-line-and-column-breaks-together.md).
Require the first body line in the same slot.
Keep a run-in heading on one line with a default gap of one body em.
Keep the supplied font and size.

Center one cut-in line across two body lines and longer headings across three.
Use one heading line through six characters, two through twenty, and three from twenty-one.
The English text leaves twenty-one open.
The Japanese text includes twenty-one in the third group.
Use half a body em of indent and at least one body em of clearance.
Round the occupied width up to whole body cells.

## Alternatives

Merging the text changes byte offsets.
Moving text after composition can hide legal breaks.

## Consequences

An orphaned heading fails placement.

## Confirmation

Check uneven divisions, final slots, both writing modes, and the examples in Figures 221 through 226.
