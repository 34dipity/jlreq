---
date: 2026-12-28
status: proposed
---

<!-- SPDX-FileCopyrightText: 2026 jlreq contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Validate document requests independently of the sample engine

## Context

[ADR 0025](0025-three-product-layers.md) assigns engine comparisons to the conformance runner.
A shared page constructor could reject a valid request before the runner sends it to an engine.

## Decision

Validate request fields in the protocol layer.
Check [page dimensions](derive-page-geometry-from-the-character-grid.md) with integer arithmetic, including the reserved area for parallel notes.
Preserve the order of [field errors](report-request-errors-in-field-order.md).
Only the sample engine converts the checked fields into layout types.

## Alternatives

Sharing the page constructors would avoid two copies of the dimension checks.
An incorrect calculation would then pass both checks.

## Consequences

A change to a page constraint can affect both readers.
Recorded dimensions must match the requested grid independently of the sample engine.

## Confirmation

Run paragraph and document cases with all four engines.
Use `xtask purity` to reject a reference to the layout crate in the protocol or runner.
Build the runner with only `tokio` and `serde_json` to check the dependency boundary.
Revisit the boundary when another engine needs the Rust conversion code.
