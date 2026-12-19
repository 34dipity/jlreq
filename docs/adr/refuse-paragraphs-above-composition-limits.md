---
date: 2026-12-17
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Refuse paragraphs that exceed the construct or tab stop limit

## Context

A valid request with 4,097 tab stops fits in one protocol line.
Rust stopped continuous streams and refused paginated blocks.
Three engines composed both requests.

## Decision

Apply the [core limits](../../crates/jlreq-core/src/limits.rs) of 4,096 constructs and 4,096 tab stops per paragraph.
Count notes and empty paragraphs.
Preserve [validation and illustration priority](../design/conformance.md).
Report refused breaks first within a paragraph, then excess constructs, then excess tab stops.
Return `compose.construct-limit` or `compose.tab-stop-limit` with the entire UTF-8 byte range.
Include the document element identifier where applicable.
Discard partial output and continue.
Recorded ranges must start at zero.

## Alternatives

Fatal errors discard later requests.
Truncation can change line breaks.

## Consequences

Readers need two more codes.
Apply matching guards to the archived [Haskell cost comparison](0041-haskell-native-source-proof-fragments.md) in memory.
Keep the archive intact.
Revisit the project limits when core defaults change.

## Confirmation

Check both boundaries, invalid ranges, competing refusals, stream continuation, and the four predicates in Lean.
