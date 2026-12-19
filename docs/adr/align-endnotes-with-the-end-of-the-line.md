---
date: 2026-12-15
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->



# Align endnotes with the end of the line

## Context

[JLReq §4.2.4](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_endnotes_in_vertical_writing_mode_or_horizontal_writing_mode) gives examples with indents of 16 or 23 points for 7-point notes on a 387-point line.
[Figure 249](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#fig3_2_16) uses 16.

## Decision

Place each endnote at its declared position after the paragraph containing its mark.
Keep the mark as a byte offset in the referenced paragraph.
Measure the number and its following space as part of the supplied text.

Fit whole cells with the indent nearest two body ems.
Prefer a longer indent in a tie.
An explicit cell count overrides the default.
Indent continuations by two more cells by default or one by request.
Use half the body line gap by default.

## Alternatives

An exact two-em indent leaves 369 points for the example.
Seven doesn't divide 369.

## Consequences

Reserve whole body lines for each fragment.
Put spare space after the fragment, or before it at the column end as in [Figure 250](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#fig3_2_17).

## Confirmation

Check both lengths, both writing modes, continuations, and column edges.
