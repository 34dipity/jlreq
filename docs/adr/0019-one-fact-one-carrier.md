# ADR-0019: one fact has one carrier

- Status: accepted
- Date: 2026-08-06

## Context

Duplicating a measured size, a specification constant, or a policy choice creates states whose copies disagree.
Precedence rules only hide that contradiction.

## Decision

A caller measurement is carried by the measured object.
A specification constant is derived from specification data.
A policy choice is carried by `Style`, with a typed per-construct override only where the public API promises one.
Derived values are computed at one boundary and transported without a second configurable source.

Validation compares different facts that constrain each other; it does not preserve duplicate carriers of the same fact.

## Consequences

Contradictory duplicates are removed from the API instead of reconciled at runtime.
New fields require identifying their unique owner before implementation.
