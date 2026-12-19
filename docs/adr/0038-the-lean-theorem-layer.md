---
date: 2026-09-26
status: accepted
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Prove general arithmetic and search laws in Lean

## Context

Finite paragraph tests can't establish a property for every list length.
A theorem about integers alone can't establish how Rust handles overflow.

## Decision

Keep the [Lean package](../../proofs/lean/README.md) independent of Cargo.
Pin the toolchain, review theorem statements and witnesses, and check the exported declarations and their assumptions.
Compare model outputs with executable code using shared vectors.

## Alternatives

Increasing a bounded search limit checks more examples but leaves a finite domain.

## Consequences

Theorems apply to the stated models.
Each connection to implementation code needs its own [verification step](../design/reference-proof-boundaries.md).

## Confirmation

Run `just lean-gate` and its rejection tests.
Revisit a statement when an assumption excludes an input that the public contract accepts.
