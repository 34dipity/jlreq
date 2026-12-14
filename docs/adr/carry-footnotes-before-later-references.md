---
date: 2026-12-14
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->


# Carry footnotes before later references

## Context

[JLReq §4.2.5](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#processing_of_footnotes_in_horizontal_writing_mode) puts horizontal footnotes at the foot of the column containing the mark.
Overflow precedes local notes in the following column.

## Decision

Represent the mark by the byte offset of a measured cluster in an identified paragraph.
Read notes in reference order, preserving document order at a shared mark.
Queue measured note lines, including the original source ranges.
Reserve a separator and note space when choosing a column break.
Link both ends of a split to the adjacent fragments.
Return a refusal if an empty column can't hold a single pending line.

## Alternatives

Appending a note loses the mark's column.
Filling all body lines first can leave the mark without room for its note.

## Consequences

The page search must distinguish states with different pending lines.
A column can contain only carried notes.
Use the measured note size to align whole characters at the right edge.

## Confirmation

Check continuations across column and page boundaries.
Verify the two line lengths in §4.2.5.
Revisit when a mark can span two paragraphs.
