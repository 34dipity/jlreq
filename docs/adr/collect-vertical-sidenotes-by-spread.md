---
date: 2026-12-15
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Collect vertical sidenotes by spread

## Context

[JLReq §4.2.6](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_sidenote_in_vertical_writing_mode) places vertical sidenotes at the left of the lowest column on the odd page.
[Figure 257](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#fig3_2_24) includes a reference from the preceding even page.

## Decision

Hold references in order until the last column of the spread.
Reserve the note lines and a thin rule before choosing a body break.
Carry overflow to the next spread ahead of local notes.
Provide an explicit option to use earlier columns.

Before an explicit page or recto break, put notes after the section's last body line, regardless of parity.
Leave any surplus after the notes.
Finish overflow from the first column of the following page before applying the break.

## Alternatives

Reusing horizontal footnote placement would put a page 2 note beside its mark.
The vertical note belongs on page 3.

## Consequences

Pending references distinguish page search states.
A spread can contain a column of notes alone.

## Confirmation

Check the opening page, both pages of a spread, overflow, and forced breaks.
