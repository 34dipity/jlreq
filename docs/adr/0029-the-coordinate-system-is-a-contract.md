---
date: 2026-09-06
status: accepted
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Define the coordinate space for drawing

## Context

An advance needn't equal the distance to the next cell.
A drawing origin alone doesn't identify the baseline.

## Decision

Define the logical axes, cell corner, baseline conversion, and line extent in the [geometry contract](../design/geometry.md).
Check the physical placement after composition.
Record the supplied coordinate, charged advance, and actual step in the trace.

## Alternatives

Checking only core coordinates misses errors in the conversion a renderer consumes.

## Consequences

Renderers can derive consistent positions from the public result.
Changes to the coordinate contract affect drawing and editing together.

## Confirmation

Run `just verify` and compare the `draw.cell` and `draw.line` events with the result.
Revisit the contract if a transform needs another reference point.
