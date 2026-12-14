---
date: 2026-12-15
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->


# Prefer earlier illustrations on equal cuts

## Context

A [reference line](keep-reference-lines-during-illustration-placement.md) can move to the same column by displacement or by an earlier break.
With six lines per column, a three-line illustration at line four, and table rows of two and four lines, either layout leaves three unused lines before the table continues.
The illustration occupies a different column in each layout.

## Decision

Keep the [existing order](choose-line-and-column-breaks-together.md) for line scores, page costs, and text cuts.
On equality compare the absolute columns of relative illustrations in reference order.
Prefer the earlier column at the first difference.
Apply this project choice when pruning prefixes and selecting the complete layout.

## Alternatives

Insertion order depends on the queue and the map implementation.
Comparing illustrations before text cuts could change a preferred line break.

## Consequences

Each path already records illustration positions.
The comparison reads them only on a tie.

## Confirmation

Check both writing modes with one and two columns.
Reverse candidate order and compare the selected illustration.
