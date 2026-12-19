---
date: 2026-08-28
status: accepted
---

# Separate text layout, measured composition, and conformance

## Context

A measured-only library requires every caller to handle font selection, shaping, and Unicode processing.

## Decision

Let `jlreq` shape UTF-8 text using explicit font bytes and return a self-contained `TextLayout`.
Keep `jlreq-core` dependency-free for measured inputs.
Use `jlreq-conformance` for cases, protocol handling, and engine comparisons.

## Alternatives

One library would ease installation but force font dependencies on callers that already supply measurements.

## Consequences

A caller can choose either input level.
Font bytes define reproducibility and applications remain responsible for drawing.

## Confirmation

Run `just purity`, `just api`, and the package checks.
Revisit the split if a common measured use case starts requiring the font stack.
