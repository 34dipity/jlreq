---
date: 2026-12-17
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Return search limits as layout refusals

## Context

Rust stopped on a valid 69-character paragraph at 8,000,001 units.
Three engines continued.
[Line costs](../decisions/line-break-cost.md) leave the budget to each implementation.

## Decision

Follow the [paragraph search](../../crates/jlreq-core/src/pipeline/composition.rs) and its [8,000,000-unit budget](../../crates/jlreq-core/src/limits.rs).
Count each inspected start, including forbidden starts.
With constructs or line tabs, add the cluster span and total construct count per reachable pair.
Add the span plus one if the line contains a tab.
Respect mandatory breaks, pruning, and the second widow pass.
Reset per continuous paragraph or note.
Preserve the [joint page budget](choose-line-and-column-breaks-together.md).

Return `compose.transition-limit` with the entire UTF-8 byte range and the block or note identifier where applicable.
Discard partial output and continue.
Accept recorded offsets starting at zero.

## Alternatives

Fatal errors lose later requests.
Counting all pairs would reject long paragraphs that pruning admits.

## Consequences

Optimizations must preserve the count.
Revisit the count if the search changes.

## Confirmation

Test both protocols at 8,000,000 and 8,000,001.
Compare stream continuation across all six pairs.
