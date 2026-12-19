---
status: accepted
---

# Preserve the weighted allocation invariant at each step

## Context

The initial sums alone can't establish the numerator bound for each later comparison.

## Decision

Translate the zipped fold, accumulator, ceiling predicate, arithmetic, and state fields.
Derive the full capacity bound from `levelBelow`.
Prove that the next numerator plus full capacity equals the target and that `levelStep` preserves the invariant, including a zero denominator.

## Alternatives

Assuming that full capacity fits the target would assume the main result.

## Consequences

The transition supplies the bound needed by [ADR 0051](0051-source-derived-ceiling-comparison-refinement.md).
The [proof](../design/reference-proof-boundaries.md) must also preserve prior full classifications.

## Confirmation

Exercise open and full rooms together and require a translated accumulator change to fail the original claim.
Revisit the invariant if settlement changes.
