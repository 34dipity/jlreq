---
date: 2026-12-16
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Write compact JSON in the Rust engine

## Context

The [protocol](../design/conformance.md#versioning) specifies response bytes.
[Source extraction](extract-input-decisions-from-engine-entry-points.md) stops at `serde_json::to_writer`.
The map implementation can change with Cargo features.

## Decision

Keep the JSON value representation.
Write objects in decoded UTF-8 key order and arrays in input order.
Write integers in decimal.
Escape ASCII controls, quotation marks, and reverse solidus bytes.
Copy every remaining byte.
A multibyte scalar contains no ASCII bytes.

## Alternatives

Extracting the serializer would require visitor dispatch and formatter implementations.
Reconsider if the library supplies a verified compact writer.

## Consequences

The sample engine must maintain the escaping rules.
Sorting needs temporary space proportional to the number of fields.

## Confirmation

Compare exact bytes across all four engines for control characters and supplementary scalars.
Reject changes to the order, delimiters, or escape branches.
Prove the output follows the protocol in Lean.
