---
date: 2026-09-06
status: accepted
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reserve annotation space on the drawing side

## Context

A bare line followed by ruby exposed an overlap.
The former calculation enlarged the box without moving the body.

```rust,ignore
line.block_extent = line.block_extent + attachment_extent + mirrored_extent;
```

## Decision

Place the leading annotation inside its own line and offset the body by the reserved extent.
Reorder consecutive cells of a construct as a unit.
[ADR 0043](0043-line-bidi-levels-and-lane-ownership.md) refines nested lane ownership.

## Alternatives

Charging the preceding line for the next annotation would require looking ahead and leave the first line unresolved.

## Consequences

The [measured overlap](../design/annotation-reservation.md) disappears.
Reordered furiwake keeps its lanes together.

## Confirmation

Compare every annotation with other lines and run the reordered furiwake test.
Revisit the grouping if a nested construct separates during reordering.
