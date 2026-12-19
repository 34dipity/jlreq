---
date: 2026-08-05
status: accepted
---

# Exclude forbidden breaks before comparing costs

## Context

A long inseparable run can make every legal path cost more than a fixed penalty.

## Decision

Use distinct types for permission and cost.
Admit only permitted boundaries to the search.
Both search modes apply reduction, hanging, and expansion in the same order.
Reject incompatible style choices during construction.

## Alternatives

A large numeric penalty simplifies optimization but lets an expensive paragraph override a prohibition.

## Consequences

The search can report failure when every break violates a constraint.
Increasing a cost can never permit a forbidden break.

## Confirmation

Compare both searches on an inseparable run and inspect the [line cost rules](../decisions/line-break-cost.md).
Revisit admissibility if a new policy permits an explicit exception.
