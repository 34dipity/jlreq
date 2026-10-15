# ADR-0021: expansion belongs to a boundary

- Status: accepted and implemented
- Date: 2026-08-08

## Context

Table 1 assigns reducible spaces to a preceding or following character.
Table 6 assigns expansion to a class-pair boundary, including boundaries where Table 1 supplies no space.
Attaching both facts to one conditional-space value makes those Table 6 cells unreachable.

## Decision

Reduction remains attached to the Table 1 component it can shrink.
Expansion is read once from Table 6 for the boundary and becomes one `ExpansionSite` independent of Table 1 components.
The site carries its weight, optional bound and stage, and residual status.
Rule provenance is emitted separately from the amount.

Generated-table attestation rejects matrix shapes that violate these carrier assumptions.

## Consequences

A solid boundary can expand without inventing a zero-width space or a referent.
Expansion and reduction are independently observable and adjustable.
