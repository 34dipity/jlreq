---
date: 2026-10-14
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Limit Rust syntax printing to development tests

## Context

The [parser tests](../../xtask/tests/rust_source.rs) must print native Rust syntax trees for comparison.
The production checker has a closed dependency set.

## Decision

Permit `quote` only in `xtask` development dependency tables.
Track each declaration by dependency kind across named and target-specific tables.
Keep every other crate's permitted additions unchanged.

## Alternatives

A package-wide exception would also permit a normal or build dependency with the same name.

## Consequences

The syntax tests can compare printed trees.
Manifest policy and dependency license checks remain independent.

## Confirmation

Run `just purity` on mixed development and normal declarations and check the [Kani harnesses](../../xtask/src/purity/kani_laws.rs).
Revisit the scope if a production tool needs syntax printing.
