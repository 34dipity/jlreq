---
status: accepted
---

# Derive the ceiling comparison from its production predicate

## Context

A saturated product can hide a reversed comparison or a swapped weight.
The equality boundary decides which sites close.

## Decision

Translate `WeightedLevel::holds_ceiling` with distinct roles for capacity, weight, numerator, and denominator.
Check the method, types, primitive bindings, multiplication, and comparison before generating the claim.

## Alternatives

Assuming small capacities would exclude the saturation boundaries the check must cover.

## Consequences

The comparison covers the admitted scalar inputs.
[ADR 0052](0052-source-derived-weighted-level-transition.md) addresses preservation of the numerator bound.

## Confirmation

Require equality and both saturation witnesses.
Compare the [translation](../design/reference-proof-boundaries.md) before and after printing and parsing.
Review the proof when a bound or comparison changes.
