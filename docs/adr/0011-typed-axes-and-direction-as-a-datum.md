---
date: 2026-08-05
status: accepted
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Distinguish positions and lengths on each logical axis

## Context

An integer alone can't tell an inline position from a block length.

## Decision

Seal `Axis` to `Inline` and `Block`.
Represent positions with `Offset<A>` and signed lengths with `Extent<A>`.
Use `WideOffset<A>` and `WideExtent<A>` for exact intermediate values.
Keep `WritingMode` as an input.

## Alternatives

Raw coordinates simplify conversions but let an operation combine unrelated axes.

## Consequences

The type system rejects mixed axes.
Renderers convert logical coordinates to physical positions.

## Confirmation

Use `just direction` to check mode branches and the type tests to check invalid operations.
Revisit the model if another independent axis becomes necessary.
