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
Translate supported Rust cost expressions to `SMT-LIB` for Z3.
Use Miri to interpret the selected arithmetic, text, and font tests.
Treat missing tools, timeouts, and unknown results as unresolved.

## Alternatives

Testing hand-written arithmetic alone would leave a gap between the model and production branches.

## Consequences

The pruning proof assumes a valid lower bound, and the [search tests](../../crates/jlreq-core/src/pipeline/tests/search.rs) check that bound on a finite set of lines.
The reservation proof covers a scalar operation.
Neither establishes full layout correctness.

## Confirmation

Run `just kani`, `just smt`, `just smt-selftest`, and `just miri-check`.
Review the [proof boundaries](../design/reference-proof-boundaries.md) when a helper or caller changes.
