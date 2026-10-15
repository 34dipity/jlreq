<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# ADR-0048: Checked native refinements for scalar layout models

- Status: proposed
- Date: 2026-10-15
- Extends [the Lean theorem layer](0038-the-lean-theorem-layer.md) and [source member metrics](0047-source-member-annotation-metrics.md).

## Context

Centered field expansion combines a moving target, a fixed origin floor, integer halving and terminal exclusions.
Its useful contract includes exact completion and failure of every smaller nonnegative physical spacing.
An integer theorem alone cannot establish that contract for Rust's ordered saturating helpers.
Finite reference vectors also leave the implementation's other admitted inputs unchecked.
The direct combined native harnesses exceed the bounded solver operation budget after source-preserving decomposition.

## Decision

Use the [Center growth model](../../proofs/lean/Jlreq/CenterGrowth.lean) for general integer arithmetic and native Kani laws for the implementation refinement.
The model retains the original centered target, tab-distance floor, parity, both terminal exclusions and every smaller nonnegative amount.
Its reach and minimality theorems quantify unbounded integers.
Separate range theorems identify when native narrowing and saturation preserve those results.

The refinement must retain the complete admitted source domain of each claim.
The [native law module](../../crates/jlreq-core/src/pipeline/adjustment/center_growth/kani_laws.rs) checks the original wide inputs' exact finite projection, original admission facts and checked representative frame.
The representative combines the pretab cursor, charge and ordinary reservation into their exact floor without changing nonframe inputs.
For every fitting expansion, native laws require signed target embedding and equality of the actual original and representative origins and terminal ends.
The production inverse and representative target, origin and end must match the model independently of the reach conclusion.
The actual source floor and gap must equal the mathematical frame sum and target difference before the inverse is applied.
The model groups both terminal exclusions into their nonnegative sum, while native refinements retain the individual components.
The mathematical fitting and native-range theorems then establish the domain of those source refinements for the selected response and every smaller amount.
Nonnegative content numerators connect Lean integer division to Rust truncation toward zero.

The initial original-domain bridge covers nonnegative pretab cursors and charges.
Negative pretab cursors with cancelling wide pressure require a separate checked reduction from the actual natural-attainment guard.
Scalar refinements do not establish tab-stop selection, complete rendered-unit traversal, allocation across multiple effective sites or later joint pressure.
Those connections retain their own obligations.

The Lean theorem census, frozen statements and types, nonempty witnesses, axiom audit and kernel replay remain required.
The Kani census, default safety checks, reached assertions, branch covers and exact source receipts remain required.
Both verifier gates remain authoritative.
The composed scalar contract and the full verifier inventory have distinct completion requirements.
The eight direct native reach and minimality harnesses remain registered and unfinished until their obligations receive a complete checked replacement or pass directly.

## Consequences

General arithmetic proofs can reuse a complete native refinement instead of repeating every machine operation inside one solver problem.
The additional model and its admitted domain must remain consistent with the production boundary.
A source helper, model, assumption or configuration change invalidates the corresponding evidence.
Source faults must fail their designated refinement or production assertion; a compiler error is insufficient.
Detached model proofs, finite vectors, additional resource allowance and stubbing the implementation do not close a refinement gap.
