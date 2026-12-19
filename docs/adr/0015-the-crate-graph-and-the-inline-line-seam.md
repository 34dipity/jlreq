---
date: 2026-08-05
status: superseded
---

# Separate shared units from specification references

## Context

The original crate graph needed quantities in both line breaking and inline placement.
Putting the vocabulary in either consumer would create a dependency in the wrong direction.

## Decision

The original split put quantities and axes in `jlreq-unit` and rule references in `jlreq-spec`.
The line and inline layers exchanged typed placement data.
[ADR 0022](0022-unified-public-crate-and-process-conformance.md) superseded the split.

## Alternatives

One shared crate would bring specification policy into consumers that needed only units.

## Consequences

The split required checking both ends of each shared type.
[ADR 0020](0020-the-seam-carries-no-rule-address.md) clarified the dependency direction.

## Confirmation

Compare the historical edges with the [current architecture](../../ARCHITECTURE.md).
Revisit a separate package only if an independent consumer needs those units.
