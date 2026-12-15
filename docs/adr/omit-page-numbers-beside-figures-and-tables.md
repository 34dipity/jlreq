---
date: 2026-12-15
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->


# Omit page numbers beside figures and tables

## Context

[JLReq §2.6.3](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#ways_of_arranging_running_heads_and_page_numbers) recommends hiding page numbers beside illustrations and tables.
The Japanese text describes overlap.
A full-width picture at the bottom of the grid faces a bottom number across a clear margin.
The two readings give different results.

## Decision

Follow the English recommendation by default.
Count an object as adjacent when it reaches the facing grid edge and shares a positive length with the label along that edge.
A corner alone doesn't count.

Place the number independently before spacing the running head.
Omit the number on adjacent pages without changing the count.
Apply the rule to each table fragment.
Support the overlap reading, individual page omissions, and a move from the top to the bottom center.
Keep a running head beside an object unless the document suppresses it.
Blank pages remain blank.

## Alternatives

Hiding every number on a page with artwork also hides numbers on the opposite edge.

## Consequences

Hiding a number can free space for a running head.

## Confirmation

Check both writing modes, corner contact, shared margins, and page counts.
