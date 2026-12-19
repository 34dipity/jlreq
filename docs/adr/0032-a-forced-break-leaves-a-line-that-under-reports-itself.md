---
date: 2026-09-07
status: accepted
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Exclude collapsed leading space from reduction

## Context

After a declared break, three cells spanned 1,664 units while the line reported 1,024.
The composer had removed a space twice.

## Decision

Remove a leading space from both reduction sites and indexed reduction capacity when the line already gives it zero advance.
Check hit testing at cell centers only where the point has an unambiguous owner.

## Alternatives

Clamping a reported extent would hide the incorrect cursor position.
Center alignment reproduced the same error.

## Consequences

Overflow diagnostics and alignment now use the occupied span.
The [break measurements](../design/forced-break-geometry.md) distinguish the original fault from overlapping cells.

## Confirmation

Compare indexed and direct measurements for every span and test the forced break.
Revisit the rule if a collapsed space changes the next position.
