---
date: 2026-12-14
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reserve footnote space during line search

## Context

[Carried footnotes](carry-footnotes-before-later-references.md) take space that a later body line could otherwise use.
Choosing an earlier break can keep the reference and its note together.

## Decision

Release footnote lines on the candidate containing the marked cluster.
Charge the separator once per column.
Reserve the maximal prefix below the body and any picture band.
Place each remaining line before considering the next body line.
Keep the free space and the absolute column in the [search state](choose-line-and-column-breaks-together.md).
Use the occupied area when assessing the space left at a break.

Keep each released line's registration index and destination in the candidate path.
Calculate the final positions from the bottom after assigning every note in the column.

## Alternatives

Placing notes after the body can displace an already chosen line into a different measure.

## Consequences

Continuations with equal remaining space can share search results.
The same rule applies when a new paragraph starts in the current column.

## Confirmation

Compare placement at exact fit and one unit below.
Check that a continuation precedes the next mark and survives an empty paragraph.
