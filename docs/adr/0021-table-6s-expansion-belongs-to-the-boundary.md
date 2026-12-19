---
date: 2026-08-08
status: accepted
---

# Assign Table 6 expansion to the boundary

## Context

Table 1 identifies the character whose space may shrink.
Table 6 can permit expansion even when neither character contributes a space.

## Decision

Keep reduction on the Table 1 component.
Read Table 6 once per boundary into one `ExpansionSite` with weight, bound, stage, and residual status.
Report its rule independently of the amount.

## Alternatives

Attaching expansion to each component could double the weight or require an artificial zero-width component.

## Consequences

A boundary without a reducible component can still expand.
[ADR 0014](0014-the-conditional-space-is-the-unit-of-spacing.md) continues to govern each contribution.

## Confirmation

Run `just attest` and test boundaries with zero and two components.
Revisit the model if Table 6 distinguishes two expansion sites at one boundary.
