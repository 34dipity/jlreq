---
date: 2026-12-16
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->


# Keep script bands outside page cells

## Context

[JLReq §3.7.1](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#superscripts_and_superscripts) groups superscripts and subscripts with their base characters.
[Section 4.5.1](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#line_gap_arrangement_with_ruby_and_other_objects) places protruding parts beyond the first or last line at a page or column edge.
The Japanese lists name scripts explicitly.

## Decision

Revise the script exception in the [interlinear mark proposal](align-interlinear-marks-to-the-page-grid.md).
Charge the body depth to the page grid.
Report the largest leading attachment as the offset before the cell.
A subscript extends past the trailing edge.
Keep both bands in the paragraph box for continuous layout and rendering.

## Alternatives

A 400-unit superscript fits in the 500-unit gap on a two-line grid with 1000-unit cells.
Reserving another row pushes the next line onto a new page.

## Consequences

The next body starts one pitch away.
Large attachments can exceed the gap.
Revisit the policy if adjacent scripts need collision checks.

## Confirmation

Check both writing modes, both script positions, mixed annotations and a single-row page.
