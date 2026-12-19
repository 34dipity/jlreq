---
date: 2026-12-16
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reserve a separate area for parallel notes

## Context

[JLReq §4.2.7](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_headnote_footnote_and_sidenote) aligns a parallel note with its reference in the block direction.
[The glossary](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#term.parallel-note) reserves its area when designing the grid.

## Decision

Keep the body measure and reserve a separate area of equal block extent.
Set vertical notes at the top or bottom and horizontal notes on the right or at the fore-edge.

Align each note to its reference or the first free position after the preceding note.
On overflow, work backwards from the last edge.
If the first note crosses the starting edge, pack from the start at the specified gaps and carry excess lines ahead of local notes.
Arrange notes by page unless a vertical layout requests a spread.

## Alternatives

A bottom-aligned footnote displaces the body.
A parallel note at the first line can stay level with it.

## Consequences

The body determines the references.
Note overflow can add pages without changing body breaks.

## Confirmation

Check both axes, exact fits, backward shifts, split notes, carried gaps, and impossible lines.
