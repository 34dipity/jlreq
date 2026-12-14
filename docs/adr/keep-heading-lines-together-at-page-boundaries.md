---
date: 2026-12-14
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->


# Keep heading lines together at page boundaries

## Context

[JLReq §4.1.6](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_gyoudori) reserves grid lines for a heading.
[Section 4.1.7](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_gyoudori_heading_set_in_the_bottom_of_the_page) treats pages and columns differently.

## Decision

Measure a block heading as one group.
Reserve the requested number of grid lines.
Center the group within the reservation, assigning a spare unit to the trailing side.
Move the entire group if the remaining lines can't hold it.
Reject a reservation that exceeds an empty column.

Keep at least one following body line with the heading.
In a single vertical column, a heading can end an even page because the facing page continues the text.
The caller can request a move in that case.
Use the column rule throughout a multicolumn page.

## Alternatives

Moving every stranded heading contradicts the default in Figure 217.
Splitting a heading separates related lines.

## Consequences

The placement state includes page parity.
A forced move can leave blank lines.

## Confirmation

Compare the same three-line reservation on odd and even pages with Figures 216 and 217.
Revisit when the body resumes outside the spread.
