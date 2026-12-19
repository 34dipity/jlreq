---
date: 2026-12-15
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->


# Align interlinear marks to the page grid

## Context

[Paragraph lines](0031-a-line-reserves-annotation-space-on-the-wrong-side.md) enclose their attachments.
[Figure 303](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#fig3_5_3) puts annotations outside the first cell.

## Decision

On a page, align a reference mark with the end of its base.
Clamp its start to the available line start as in [figures 245 and 246](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#the_processing_of_the_reference_mark).
A mark of width 6 on a base ending at 10 starts at 4.
A base ending at 3 moves the mark to 0.

Keep the paragraph box.
Record how far ruby, emphasis dots, and reference marks extend before the grid cell.
Exclude their extra depth from the grid advance.
Preserve independent space for scripts.
Apply the offset when placing glyphs and expose it on measured page rows.
Keep continuous layout unchanged.

## Alternatives

Centering misses the word boundary.
Moving the cell displaces the text on the first line.

## Consequences

A renderer can draw glyphs outside the page grid.

## Confirmation

Compare both writing modes, check the first line, and verify equal body steps with and without the marks.
