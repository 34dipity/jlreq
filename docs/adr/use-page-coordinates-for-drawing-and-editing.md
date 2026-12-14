---
date: 2026-12-14
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->


# Use page coordinates for drawing and editing

## Context

[ADR 0027](0027-the-layout-is-the-editor-surface.md) makes the layout the editing surface.
[ADR 0034](0034-the-block-axis-is-a-search-with-no-specification.md) partitions continuous lines into regions.
A page can have different measures on consecutive lines.
Two pages can contain a character at the same point.

## Decision

Extend the layout with page and column ranges into one array of lines.
Expose the common result as `DocumentLayout` and keep `TextLayout` for compatibility.
Keep continuous layout as the default.
A page format selects [joint break selection](choose-line-and-column-breaks-together.md).

Keep byte ranges in the original source.
Move each `GlyphPlacement`, empty cell, and line into the page coordinate system together.
Identify the page in editing queries that need to distinguish repeated positions.
Preserve [reading order](preserve-block-identity-across-page-breaks.md) across pages.

## Alternatives

An independent editor layout could select different breaks.
One unbounded canvas could overflow fixed point coordinates.

## Consequences

Page selection needs an explicit number.
Existing continuous region flow keeps its contract.

## Confirmation

Test both writing modes with identical points on consecutive pages.
Confirm that the bytes, caret, and selection match the drawn cells.
