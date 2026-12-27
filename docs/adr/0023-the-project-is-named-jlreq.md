---
date: 2026-08-23
status: accepted
---

# Name the project after JLReq

## Context

The library implements a pinned edition of Requirements for Japanese Text Layout.
The name must distinguish the project from the edition it follows.

## Decision

The [proposal for separate protocol names](name-the-conformance-protocols-after-their-requests.md) replaces only the paragraph protocol name.

Use `jlreq`, `jlreq-core`, and `jlreq-conformance` for the three packages.
Keep `jlreq.conformance/1` for the paragraph protocol and identify JLReq and Unicode revisions independently.

## Alternatives

Embedding an edition in package names would force a rename whenever the source edition changes.

## Consequences

Historical records and upstream text keep their original names.
Protocol versions can evolve independently of the specification.

## Confirmation

Check package and protocol names with `just repository`.
Revisit the name if the implemented scope expands beyond Japanese composition.
