---
date: 2026-08-05
status: accepted
---

# Accept measured advances from the caller

## Context

[ADR 0001](0001-no-std-no-io-no-font-in-core.md) excludes font loading from the core.
A character can have different advances in different fonts.

## Decision

Supply text, measured advances, and the ideographic em together.
Resolve JLReq spacing fractions using the supplied em.

## Alternatives

An internal font lookup could measure missing advances but would duplicate fallback and depend on local fonts.

## Consequences

Callers choose fallback before layout.
A saved measurement can reproduce a line break without the original font.

## Confirmation

Replay a paragraph with the same advances and compare line boxes.
Revisit the input contract if two shapes with identical supplied metrics need different placements.
