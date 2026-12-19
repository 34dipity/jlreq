---
date: 2026-12-14
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Identify paragraphs by original source range

## Context

An editor needs offsets into the original text.
[Document messages](preserve-block-identity-across-page-breaks.md) identify the source of each block independently.

## Decision

Let callers name whole paragraphs in the original UTF-8 string.
Exclude paragraph separators from the range.
Keep unnamed text in the flow.
Store each name once and expose the source range through the document and layout.
Treat headings and footnotes as roles of named paragraphs.

Interpret a reference as a block name and a byte offset within its paragraph.
Resolve references after collecting all names.
Require a cluster boundary in body text.
Keep measured illustrations and tables outside the text.

## Alternatives

Concatenating new strings while building the document would change offsets at paragraph boundaries.

## Consequences

Names must be unique across element kinds.
Ranges must agree with the paragraph segmentation used for shaping.
Page placement can change the reading order of a footnote without changing its source.

## Confirmation

Check mixed paragraph separators, two paragraphs with identical text, and a split across pages.
Round-trip names and references in [document bundles](replay-page-grids-and-document-references.md).
