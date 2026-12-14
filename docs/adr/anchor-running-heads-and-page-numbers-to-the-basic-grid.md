---
date: 2026-12-15
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->


# Anchor running heads and page numbers to the basic grid

## Context

[JLReq §2.6](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#running_heads_and_page_numbers) keeps the margins stable when the text area shrinks.
Figures 50 and 52 show the difference between the basic grid and a local text area.

## Decision

Position measured labels after pagination.
Use the original grid and the physical page side.
Count blank pages and hide both labels on them.
Keep labels optional so an existing document needs no invented text or metrics.

By default, place horizontal running heads in the top margin and numbers in the bottom margin.
In vertical books, leave one body em and inset both labels by one body em.
In horizontal books, align both labels with the outer edge and leave one and a half body ems.
The latter clearance is a project choice.
Round fractional clearances up.

## Alternatives

Aligning to individual lines moves a label when a picture narrows the text.

## Consequences

Coordinates can be negative.
The caller supplies measured copy and leaves sufficient trim space.

## Confirmation

Compare both page sides with Figures 50, 53, and 54.
Revisit the defaults when a new binding direction changes page parity.
