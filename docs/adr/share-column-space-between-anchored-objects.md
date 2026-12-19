---
date: 2026-12-14
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->


# Share column space between anchored objects

## Context

[JLReq §4.2.5](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_footnotes_in_horizontal_writing_mode) places footnotes at the foot.
[JLReq §4.4.6](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_dividable_tables) reserves space for other figures and tables before splitting a table.
A table can fit the full column yet overlap a footnote.

## Decision

Track a common column position, the free interval, and outstanding continuations.
Release objects in reference order after their body line or indivisible heading.
For simultaneous marks, reserve footnotes first, then illustrations, then tables.
Keep input order within each kind.
The tie order and the default of keeping the grid positions are project choices.
Preserve every original line and attachment or refuse the entire layout.
Use physical column order for output and keep logical indices on every item.

## Alternatives

Independent passes can use the same bottom edge twice.
Choosing one pass by object type can drop other objects.

## Consequences

A search state must distinguish different free intervals and pending objects at the same text offset.
Only identical remaining problems can share a result.

## Confirmation

Test concurrent marks, a displaced table continuation, and a heading before a carried footnote.
