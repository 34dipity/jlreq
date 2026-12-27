---
date: 2026-10-13
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Check implementation bounds alongside general proofs

## Context

Theorems about mathematical integers leave open how fixed-width production expressions behave.

## Decision

Use Kani for [pruning](../../crates/jlreq-core/src/pipeline/search/kani_laws.rs) and tab reservations.
Use Lean to relate the measured steps to the cost of each earlier start.
Translate supported Rust cost expressions to `SMT-LIB` for Z3.
Use Miri to interpret the selected arithmetic, text, and font tests.
Treat missing tools, timeouts, and unknown results as unresolved.

## Alternatives

Testing hand-written arithmetic alone would leave a gap between the model and production branches.

## Consequences

The pruning proofs cover a measured step in Rust and arbitrary sequences of steps in Lean.
The [search tests](../../crates/jlreq-core/src/pipeline/tests/search.rs) check a finite sample of the inputs that layout supplies to the models.
The reservation proof covers a scalar operation.
The proofs leave the correctness of the complete layout open.

## Confirmation

Run `just kani`, `just lean-gate`, `just smt`, `just smt-selftest`, and `just miri-check`.
Review the [proof boundaries](../design/reference-proof-boundaries.md) when a helper or caller changes.
