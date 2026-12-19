---
date: 2026-08-05
status: accepted
---

# Use integer arithmetic for layout

## Context

A rounding difference at the measure can move a whole cluster to another line.

## Decision

Keep core geometry in caller units and JLReq fractions in the units of [ADR 0007](0007-two-scalars-and-the-fixed-point-unit.md).
Use wide intermediates and define overflow behavior at each conversion.
Validate and quantize floating-point input to signed 26.6 values at the library boundary.

## Alternatives

Floating-point accumulation simplifies scaling but can change a borderline fit.

## Consequences

Callers choose precision before composition.
Identical inputs permit exact comparisons across engines.

## Confirmation

Run `just purity` and the arithmetic boundary tests.
Revisit the unit contract if a required fraction loses precision before resolution.
