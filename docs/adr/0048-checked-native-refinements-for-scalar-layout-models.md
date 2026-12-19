---
date: 2026-10-15
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Check centered field growth in Lean and Rust

## Context

Parity, an origin floor, and terminal exclusions change how much a centered field grows.

## Decision

Use the [Lean model](../../proofs/lean/Jlreq/CenterGrowth.lean) to prove reach and minimality over integers.
Check the production helpers with Kani, including signed targets, both exclusions, and saturating arithmetic.

## Alternatives

Shared vectors can expose a mismatch but can't establish minimality for every smaller amount.

## Consequences

The arithmetic theorem and the native checks have distinct scopes.
A model proof leaves any unfinished implementation checks open.

## Confirmation

Compare the initial and expanded origins and terminal ends in each admitted case.
Revisit the [connection](../design/reference-proof-boundaries.md) whenever the Rust operations or range assumptions change.
