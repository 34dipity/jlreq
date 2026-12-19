---
date: 2026-08-05
status: accepted
---

# Share one pipeline across writing modes

## Context

Horizontal and vertical writing share most classification and spacing rules.

## Decision

Use logical inline and block axes.
Pass `WritingMode` to rules that depend on direction.
Pass character orientation and mode-specific constructs as data.

## Alternatives

Separate pipelines would simplify individual direction branches but duplicate every shared rule.

## Consequences

A change to a shared rule reaches both modes.
Renderers must map logical coordinates to the device.

## Confirmation

Run `just direction` and compare paired horizontal and vertical cases.
Revisit the abstraction if a new mode requires a different sequence of composition steps.
