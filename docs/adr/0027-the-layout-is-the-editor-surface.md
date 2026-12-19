---
date: 2026-09-01
status: accepted
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Use the composed layout for editing

## Context

An editor needs visual motion, selection, and line navigation in the same coordinate system as drawing.

## Decision

Put editing operations on `TextLayout`.
Apply `ParagraphStyle` only to whole paragraphs and reject overlapping or partial ranges.
Lower script positions to the requested side and reserve space on each side in use.

## Alternatives

Rebuilding visual order in each editor can disagree with the placement of bidirectional runs or split a cluster.

## Consequences

Editors can reuse layout geometry.
A style ending at the start of a blank paragraph leaves that paragraph to the following range.

## Confirmation

Check caret motion, filled selections, and neighboring styles on blank lines.
Revisit the surface if an editor needs information unavailable in a composed layout.
