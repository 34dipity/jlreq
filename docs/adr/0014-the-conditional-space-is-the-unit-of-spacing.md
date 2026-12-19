---
date: 2026-08-05
status: accepted
---

# Keep each conditional space with its referent

## Context

A boundary can combine fractions of two characters with different em sizes.
A single distance loses the unit of each fraction.

## Decision

Keep at most one contribution per neighbor, with its amount, referent, reduction rule, and source.
Distinguish rigid space, continuous reduction to a floor, and the two permitted values in §3.1.9.
[ADR 0021](0021-table-6s-expansion-belongs-to-the-boundary.md) assigns expansion to the boundary.

## Alternatives

A continuous interval for every space would admit a quarter em where only a half em or solid setting is legal.

## Consequences

When spacing changes, preserve both the source of each amount and any discrete choices.

## Confirmation

Run `just attest` over Table 1 and its overrides.
Revisit the bound if one referent contributes two independent terms.
