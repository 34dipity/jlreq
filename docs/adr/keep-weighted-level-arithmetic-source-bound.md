---
date: 2026-12-15
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->


# Keep weighted level arithmetic connected to its caller

## Context

ADRs 0050 through 0052 connect the actual capacity and weight sums, ceiling test, and conditional step to Lean.
The integer policy confines saturating operations to the arithmetic and unit modules.
The level calculation has no dependency on line composition.

## Decision

Keep the weighted level in an inline module in `arith.rs`.
The line allocator passes the requested amount, weights, and capacities directly to its constructor.
Select the unique active module from the parsed production file and check the caller, module links, and constructor before translating its expressions.
Keep the existing supported syntax and integer domains.

## Alternatives

Wrapping each saturating operation adds call edges and requires the translator to resolve more arithmetic primitives.

## Consequences

The arithmetic layer computes quotas.
The line allocator retains the ordering of sites and assigns remaining units.
The conditional step theorem still requires its level invariant.

## Confirmation

Run `just native-sum` and the extraction tests.
Reject changes to the caller, inactive or duplicate modules, and substitutions in the admitted expressions.
