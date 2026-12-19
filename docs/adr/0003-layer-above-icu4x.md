---
date: 2026-08-05
status: accepted
---

# Separate composition from Unicode processing

## Context

Japanese composition needs break opportunities and shaped advances.
Callers may already use a Unicode library and a shaper.

## Decision

Accept measured text and candidate breaks in the core.
Apply JLReq rules and return placements.
[ADR 0025](0025-three-product-layers.md) assigns shaping and bidirectional processing to the higher-level library.

## Alternatives

A core tied to ICU4X could derive break opportunities directly but would constrain independent callers.

## Consequences

The core can serve different text stacks.
Each caller must map measurements to source ranges.

## Confirmation

Build the core for WebAssembly and run the measured paragraph cases.
Reconsider the inputs if a placement rule requires a property known only during shaping.
