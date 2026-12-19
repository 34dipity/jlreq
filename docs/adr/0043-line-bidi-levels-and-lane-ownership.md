---
date: 2026-10-13
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reset line levels before visual reordering

## Context

A wrapped space can keep the wrong paragraph level.
Grouping only inner constructs can split the lanes of an enclosing furiwake.

## Decision

Apply Unicode Bidirectional Algorithm rule L1 to the completed line before L2.
Reuse the checked paragraph source and levels.
Give lane restarts to the outermost lane construct and visual grouping to the widest structural span.
Keep public attribution independent.

## Alternatives

Reanalyzing a line alone would lose paragraph context.
Reordering individual cells could separate a lane restart from its text.

## Consequences

Drawing and editing see the reset levels.
Missing output indices produce `bidi.invalid-state`.
The proposal refines [ADR 0031](0031-a-line-reserves-annotation-space-on-the-wrong-side.md).

## Confirmation

Check [wrapped text](../../crates/jlreq/tests/bidi_lines.rs) and [nested constructs](../../crates/jlreq/tests/bidi_atomic_constructs.rs).
Revisit grouping if a valid line splits an atomic span.
