---
date: 2026-12-14
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->


# Keep source order across footnote fragments

## Context

A [footnote](carry-footnotes-before-later-references.md) can appear on two pages.
The source paragraph can come before its mark or after unrelated body text.

## Decision

Store lines in page and column order, with body lines before note lines.
Index the same lines by original byte offset for editing and coverage.
Keep the first and last lines of each source paragraph across fragment boundaries.

Use the font size at the start of the note to choose the whole-character measure.
Reserve the measured depth of each line.
Keep the paragraph identity, its reference, and links to both adjacent fragments.

## Alternatives

Storing a second layout for notes would give selection and hit testing separate coordinate systems.

## Consequences

The source index costs one integer per line for a document with footnotes.
Continuous text needs no index.

## Confirmation

Check forward references, split notes, selection, and exact source coverage.
Reject references to headings, other notes, and cluster interiors.
