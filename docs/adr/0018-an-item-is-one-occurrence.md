---
date: 2026-08-06
status: accepted
---

# Validate shaped clusters as composition units

## Context

A cluster boundary can split a listed Appendix A pair.
Western ligatures can also span more than one character.

## Decision

Require `ShapedText::new` to cover the UTF-8 source once in order with nonempty clusters and nonnegative advances.
Reject more than one Appendix A key in a nonproportional cluster.
Keep listed pairs intact at break and construct boundaries.

## Alternatives

One scalar per cluster would reject both listed pairs and shaped ligatures.

## Consequences

Later phases can use validated ranges directly.
Proportional ligatures may span more than one scalar.

## Confirmation

Test gaps, overlaps, pair splits, and proportional ligatures.
Revisit the unit if a valid shape requires a break inside a cluster.
