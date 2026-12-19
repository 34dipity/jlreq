---
date: 2026-12-17
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Lay out the outermost warichu once

## Context

[Validation](../../crates/jlreq-core/src/paragraph.rs) admits equal and nested notes.
[JLReq §3.4](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#inline_cutting_note) describes two sublines without specifying nesting.

## Decision

Choose the outermost warichu before clipping to each line.
Place each member once and respect the outer brackets.
Keep every declaration for [break costs](../decisions/line-break-cost.md).
Preserve [annotation order](0046-construct-class-precedence.md).

## Alternatives

Declaration order preserves the original Rust lookup.
With byte ranges `0..3` then `0..4` on `abcd`, the last member loses its advance.
Dividing recursively honors every level but creates extra sublines for identical notes.

## Consequences

Note order leaves positions and advances unchanged.
Inner notes lose independent placement.
Reconsider if JLReq specifies nested sublines.

## Confirmation

Reverse the ranges in both writing modes and both protocols.
Check all four advances, coordinates, continuations, and repeated break charges.
