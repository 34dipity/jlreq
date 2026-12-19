---
date: 2026-10-13
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Check reference tab arithmetic at its call sites

## Context

A centered field's parity can change the least reservation that satisfies a tab.
A correct formula can receive the wrong field width.

## Decision

Inspect typed OCaml expressions with Compiler-libs and resolve Racket bindings with the native reader and expander.
Check the callers and translate supported expressions to the [reference proof model](../../xtask/src/reference_tab_proof.rs).
Reject unknown syntax.

## Alternatives

Comparing final coordinates alone may miss a wrong branch that happens to yield the same result.

## Consequences

Each compiler and translator remains part of the trust boundary.
Scalar results leave traversal and allocation open.

## Confirmation

Run `just reference-tab-proof` with changed operators, arguments, and clamp bounds.
Revisit the translation if an accepted language construct changes meaning.
