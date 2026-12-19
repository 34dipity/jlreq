---
date: 2026-10-13
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Connect Haskell proofs to production bindings

## Context

An independent proof can describe the intended classifier while the engine calls a different function.

## Decision

Use the [GHC frontend](../../engines/haskell/proof/Main.hs) to resolve the production entry point, names, and calls.
Have the [proof runner](../../xtask/src/haskell_proof.rs) check input identity and translate only supported expressions.
Check witnesses and assumptions in Lean.

## Alternatives

Proofs of copied functions would miss changes to production bindings and arguments.

## Consequences

The checks cover specific classification and arithmetic fragments.
General traversal, measurement, and equivalence still need independent arguments.

## Confirmation

Run `just haskell-proof`.
Require a changed branch to reach the expected theorem and fail it.
Review the [translation boundary](../design/reference-proof-boundaries.md) when the compiler changes.
