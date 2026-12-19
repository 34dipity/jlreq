---
date: 2026-12-14
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Derive page geometry from the character grid

## Context

[JLReq §2.2.4](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#elements_of_kihonhanmen) identifies the dimensions of a kihon-hanmen.
[Section 2.4.1](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#procedure_for_defining_the_kihonhanmen) establishes the grid before placing it within the trim.

## Decision

Use positive integral character, line and column counts with a square em in caller units.
Count gaps only between adjacent lines and columns.
Derive the logical extents once and exchange the axes for vertical writing.
Reject negative gaps and unrepresentable extents.
Keep zero gaps as an explicit solid setting.
Treat [§2.4.2](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#considerations_in_designing_the_kihonhanmen) recommendations on font size and line spacing as editorial advice.

## Alternatives

Dividing a trim rectangle into cells can leave a fractional character at the line end.

## Consequences

Measured paragraphs may have different fonts and advances.
The underlying page grid stays fixed.

## Confirmation

Check all four calculations in §2.4.2, including the 320 by 476 point horizontal example.
Revisit the square grid when supporting proportional page templates.
