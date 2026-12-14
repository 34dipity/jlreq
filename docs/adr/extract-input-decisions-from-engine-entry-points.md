---
date: 2026-12-15
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Prove input decisions at engine entry points

## Context

A blank line consumes bytes but leaves the message count unchanged.
A separate predicate can miss the actual test.

## Decision

Extend the [GHC](0041-haskell-native-source-proof-fragments.md) and [OCaml and Racket](0042-reference-tab-source-proofs.md) checks to the readers.
Use Rust syntax, renamed Haskell expressions, OCaml typed trees, and expanded Racket bindings.
Check the path from the executable to each decision.
Translate the supported expressions into data for a terminating Lean evaluator.
Preserve the tested values, operators, and branch order.
Reject unknown syntax or a missing call.

Compare each evaluated decision with the protocol on its reachable inputs.
Prove the preconditions from the enclosing reader.
Leave downstream calls explicit until their implementations have proofs.

## Alternatives

Digests detect edits.
Sharing a parser removes an independent check.

## Consequences

Changes to control flow may require translation changes.
Local proofs leave complete runs open.

## Confirmation

Change a production predicate, reject its conclusion in Lean, and restore the proof.
Reject an unused check and a different resolved function.
