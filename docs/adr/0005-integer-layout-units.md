# ADR-0005: layout arithmetic is integer

- Status: accepted and implemented
- Date: 2026-08-05
- Amended by: [ADR 0007](0007-two-scalars-and-the-fixed-point-unit.md)

## Context

Line-fit decisions and conformance results require exact comparison.
Floating-point accumulation would make boundary answers and fixtures platform-sensitive.

## Decision

`jlreq-core` performs layout arithmetic with integers.
Caller geometry remains in caller units; JLReq fractions use the domain defined by ADR 0007.
Wide intermediates narrow through named operations, and every possible overflow site states checked, saturating, or bounded behavior.

The facade may accept floating-point convenience input only where it immediately validates and quantizes it to signed 26.6 integers.
Purity and syntax gates reject floating-point arithmetic in the core and unstated integer behavior.

## Consequences

Identical inputs produce exactly comparable results.
Callers choose the precision of their metrics at the API boundary.
