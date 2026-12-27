---
date: 2026-12-16
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Check ruby ranges before run associations

## Context

The [protocol](../../crates/jlreq-conformance/protocol.schema.json) gives each ruby run two byte ranges.
For a three-byte base, a run ending at byte four and an invalid alignment produced different first errors.

## Decision

Apply the [field order](report-request-errors-in-field-order.md) to each range.
Require nonempty UTF-8 slices within the declared base and the annotation source.
Report `invalid constructs` on failure.

Leave counts, cluster boundaries, and ordered coverage to [ruby construction](../../crates/jlreq-core/src/construct.rs) and paragraph validation.

## Alternatives

Deferring all bounds to construction preserves some detailed errors.
It also lets a later alignment error hide an impossible byte range and requires storage for offsets wider than native indices.

## Consequences

All valid runs still pass.
Some malformed input loses a more specific association error.
Reconsider the order if the protocol adds diagnostics for individual ranges.

## Confirmation

Combine invalid ranges with an invalid alignment.
Check the base and annotation in both protocols at exact ends, inside scalars, and beyond the signed 32-bit limit.
