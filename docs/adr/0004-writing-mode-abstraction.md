# ADR-0004: writing mode is data

- Status: accepted and implemented
- Date: 2026-08-05

## Context

Horizontal and vertical Japanese composition share classification, spacing, adjustment, and line breaking.
Duplicating those paths would let fixes diverge.

## Decision

Core geometry uses logical inline and block axes.
`WritingMode` maps those axes to horizontal or vertical progression and is passed as input to the rules that depend on it.
Both modes use the same composition pipeline.
Mode-specific constructs and glyph properties remain explicit data.

The direction inventory and lint account for every direct mode branch.

## Consequences

Shared rules cannot diverge by writing mode.
Physical x/y conversion stays outside the composition core.
