---
date: 2026-12-14
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Preserve block identity across page breaks

## Context

[JLReq §2.3.2](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#major_differences_between_vertical_writing_mode_and_horizontal_writing_mode) distinguishes text progression from the physical order of pages.
An illustration or footnote may appear on a different page from its reference.

## Decision

The [proposal for separate protocol names](name-the-conformance-protocols-after-their-requests.md) replaces only the document protocol name.

Keep a logical sequence of identified blocks in `jlreq.conformance/2`.
Use byte offsets within each measured source for anchors and ranges.
Map the offsets back to the original text in the Rust API.
Keep the logical lines in one array.
Let pages reference contiguous slices.
Keep physical positions and continuation links for fragments.

Make a page grid and a continuous line measure mutually exclusive.
Read a legacy request as one continuous paragraph.
Preserve its response shape.

## Alternatives

Duplicating a paragraph in each rendered column obscures identity when a split moves.

## Consequences

The layout must validate identifiers before looking up references.
The plan must account for every fragment before it reports success.

## Confirmation

Compare a continuous paragraph with its legacy response.
Verify coverage at every column and page boundary.
Revisit the representation if a block needs more than one source.
