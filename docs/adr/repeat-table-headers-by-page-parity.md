---
date: 2026-12-14
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->


# Repeat table headers by page parity

## Context

[JLReq §4.4.6](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_dividable_tables) keeps the caption, header, and first data row together.
The Japanese text specifies rows where the English text refers to columns.
[Figure 300](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#fig3_4_15) resolves the direction.

## Decision

Use the page writing mode.
Start after the anchor line and its specified gap.
Reserve each measured row as a unit.
Move a fragment to a fresh column if its leading material and first row can't fit together.
Repeat the header on horizontal continuations and vertical continuations on even pages.
Support repetition on every fragment.
Draw the split rule on the continuation side by default and support both sides.

## Alternatives

Always repeating the header consumes space on pages 13 and 15 in Figure 300.
Omitting it on every odd page loses the first header when a table starts on page 1.

## Consequences

Track both the physical page and the first unconsumed row.
Refuse a fragment that can't make progress in an empty column.

## Confirmation

Check the four pages in Figure 300, a first header on an odd page, and a row that can't fit.
