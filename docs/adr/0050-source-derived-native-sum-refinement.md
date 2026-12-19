---
status: accepted
---

# Derive the allocator's initial sums from Rust

## Context

A distribution theorem assumes the correct starting totals.
A manually copied sum would miss a change to a production initializer.

## Decision

Translate the `held` and initial `denominator` expressions in `WeightedLevel::for_weights` from typed operations on the actual slices.
Check operand roles, widening, weight normalization, and summation before generating Lean claims.

## Alternatives

A handwritten total could still pass after the source selected a different slice.

## Consequences

The [source checks](../design/reference-proof-boundaries.md) tie the claim to the initial sums.
Later changes to the allocator need their own proof.

## Confirmation

Reject an unsupported expression before generation.
Require a supported change to the input slot or weight normalization to fail the theorem.
Review the translator when the initializer changes shape.
