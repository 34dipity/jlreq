# ADR-0007: separate specification fractions from caller geometry

- Status: accepted and implemented
- Date: 2026-08-05

## Context

JLReq states fractions of an ideographic em, while callers supply measured advances in their own integer unit.
A raw integer cannot distinguish those domains, an axis, a position, or a length.
Character sizes can also differ between the inline and block axes.

## Decision

`Em720` stores specification quantities in units of 1/720 em.
The denominator represents every fraction JLReq names exactly, including quantities restated at the half and one-third ruby scales.

Caller geometry uses `Offset<A>` and `Extent<A>`, where `A` is `Inline` or `Block`.
`Size` carries separate positive inline and block em extents.
Exact intermediate geometry uses `WideOffset<A>` and `WideExtent<A>` and narrows only at an output boundary.

An amount *u* resolved against an em of *E* caller units is ⌈*E* × *u* / 720⌉.
Each stated amount is resolved independently.
Remainder-preserving distribution is a separate operation whose parts must sum to its input.

Generated and captured specification data must represent every amount exactly in this unit.
`attest` enforces that property.

## Consequences

Specification fractions cannot enter caller geometry without the resolution bridge.
Axes, positions, lengths, and wide intermediates remain distinct types.
Changing the denominator changes generated data and conformance values and therefore requires a new compatibility decision.
