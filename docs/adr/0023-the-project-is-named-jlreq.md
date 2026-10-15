# ADR-0023: name the project jlreq

- Status: accepted and implemented
- Date: 2026-08-23

## Context

The project implements one pinned revision of Requirements for Japanese Text Layout.
Its former `kumihan` name described a broader field than its contract.

## Decision

The packages are `jlreq`, `jlreq-core`, and `jlreq-conformance`.
The wire protocol is `jlreq.conformance/1`.
The specification identifier remains independent and names its JLReq and Unicode revisions.

Historical release records and the upstream snapshot retain their original text.

## Consequences

Package, binary, repository, documentation, and protocol names identify the implemented specification directly.
