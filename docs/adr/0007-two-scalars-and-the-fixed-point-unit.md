---
date: 2026-08-05
status: accepted
---

# Resolve JLReq fractions independently in caller units

## Context

JLReq expresses spacing in fractions of an ideographic em.
Callers measure text in integer units along two axes.

## Decision

`Em720` represents each specified fraction in units of 1/720 em.
`Size` holds positive inline and block extents.
The value of *u* for an em of *E* caller units is ⌈*E* × *u* / 720⌉.
Resolve each amount on its own.
Distribution preserves the original total across all parts.

## Alternatives

Rounding the sum once changes the result when two amounts have fractional remainders.

## Consequences

Typed offsets and extents separate positions from lengths.
Wide intermediates narrow only at output boundaries.

## Confirmation

Run `just attest` and the [Lean source checks](../../xtask/src/lean/clauses.rs).
The source check requires `Each stated amount is resolved independently.` in the record.
Revisit the denominator if JLReq adds a fraction that `Em720` can't represent.
