---
date: 2026-08-06
status: superseded
---

# Keep rule addresses out of shared geometry

## Context

The original unit library had to support distribution without depending on the policy vocabulary.

## Decision

The original dependency ran from `jlreq-spec` to `jlreq-unit`.
Geometry crossed the boundary without rule addresses.
[ADR 0022](0022-unified-public-crate-and-process-conformance.md) superseded the package split.

## Alternatives

Adding rule references to placement types would introduce a reverse dependency or force both domains into one package.

## Consequences

Geometry consumers could use units alone.
The layer interpreting a rule had to preserve its provenance.

## Confirmation

Check the direction of dependencies with `just purity`.
Revisit the separation if a geometry operation needs a rule address to choose its result.
