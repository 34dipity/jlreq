<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# ADR-0039: complementary verification

- Status: proposed
- Date: 2026-10-13

## Context

[ADR 0038](0038-the-lean-theorem-layer.md) separates unbounded mathematical theorems from proofs of executable Rust.
Its model vectors establish agreement at finite inputs; they do not prove refinement for every Rust input.
The search and its cost arithmetic also need checks for finite-integer saturation, pruning ties, and supported memory operations.
Adding a verifier only helps when its checked property and connection to production are explicit.

## Decision

Kani proves the production pruning helpers in [their native harnesses](../../crates/jlreq-core/src/pipeline/search/kani_laws.rs).
The threshold proof covers every `i64` width and every `u64` incumbent overrun against an independent `i128` difference.
The soundness proof assumes that the measured width is at least the supplied lower bound, then proves that pruning cannot discard a candidate preferred by the production comparison.
This assumption leaves construction of the lower bound and optimality of the complete search as separate obligations.

The [native Jidori harness](../../crates/jlreq-core/src/pipeline/jidori/kani_laws.rs) proves the production reservation helper for every `u64` shortfall and ordinary gap, both field parities, and all three tail influences.
It establishes exact extent growth and the least remaining tab advance against every completing `u128` alternative, with reached branch covers and no input assumptions.
The caller's narrowing to `i32`, saturating additions, run traversal, and complete layout geometry are outside this scalar proof.

[The SMT gate](../../xtask/src/smt.rs) translates a restricted subset of the actual Rust cost expressions to SMT-LIB for the pinned Z3.
It reads the function signatures, constants, arithmetic expressions, and weight branches from production source.
It models `u64` saturating multiplication as the exact integer product capped at `u64::MAX`.
Unsupported syntax or types fail the gate instead of retaining an old model.
The checked domain covers shortfalls from zero through `SHORTFALL_CAP_EMS * Em720::PER_EM`, both last-line states, and every admitted adjustment preference.
Within that domain, the proof obligations establish exact squared cost, the cost ceiling, and monotonicity.
The gate requires a satisfiable input domain and a satisfiable counterexample to a deliberately false claim.
The required `smt-selftest` also removes the squared shortfall from a source fixture and requires the solver to report a counterexample to exactness.
The AST translation and the solver remain trust boundaries; no claim of a kernel-checked translation or verification of all layout behavior follows from these results.

[The Miri gate](../../xtask/src/miri.rs) interprets an explicit selection of production arithmetic, automatic break-boundary, annotation-base validation, cluster-source refusal and composer reuse, tab-reservation, region, and SFNT tests under one dated nightly.
It requires each expected test to start and succeed exactly once and checks suite totals.
Missing, ignored, duplicate, or failing tests fail the gate.
The gate builds its pinned sysroot under `target/miri-check/` with inherited interpreter overrides removed, then supplies that owned path to every probe.
Concurrent verification in another repository therefore cannot select a different sysroot or interrupt the shared automatic setup.
The short gate runs in required CI and the local CI command; the larger `miri` recipe remains available for a broader audit.
Miri examines those executions under its supported target semantics and establishes no universal memory-safety proof.

The same local commands run in required CI.
Missing tools, unknown solver results, timeouts, incomplete reports, and incompatible versions fail the applicable checks.
The checks execute against the current source each time instead of accepting reusable success receipts.

## Alternatives

TLA+ and Quint fit temporal state transitions; Alloy fits structural relations; Prolog fits independent relational specifications.
Adopt them when a concrete property of those forms has a maintained connection to production.
They add no missing evidence for these scalar arithmetic contracts merely by restating them.
Verus can establish loop invariants over supported Rust, but a separately rewritten implementation needs its own refinement argument.
Retain the existing Lean induction proofs and native Kani proofs while assessing a concrete Verus boundary.

## Consequences

These checks add bounded interpreter work and solver installation to required verification.
Changes outside the admitted SMT syntax require extending and checking the translation before they can pass.
The production lower-bound construction, complete search, shaping dependencies, and platform interfaces retain their own proof and integration obligations.
