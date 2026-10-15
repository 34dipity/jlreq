<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# ADR-0012: jlreq may add detail, never an outcome

- Status: accepted.
- Date: 2026-08-05

## Context

An extensible output enum forces callers to accept unknown variants.
A later variant can then change a caller's result while its catch-all continues to compile.

## Decision

Public inputs are constructed through named APIs and may gain optional detail.
Public outputs expose stable, total projections for the outcome a caller must act on.
New detail may not change any existing projection.

A genuinely new outcome requires a new API or a breaking release.
It is not encoded as another variant that an existing catch-all can silently absorb.

`docs/public-api.toml` and `xtask api` hold the exported surface.
Tests hold each stable projection to the output variants that implement it.

## Consequences

Callers can ignore new explanatory detail without changing behavior.
An outcome change is explicit at compile time or in the release boundary.
