---
date: 2026-12-14
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->


# Report the first byte over budget

## Context

A single read can cross both byte limits.
Checking the stream first on every read lets the buffer capacity change the diagnostic.

## Decision

Charge each input byte to the stream first.
Charge every byte except LF to the current line as well.
Report the first byte over either budget.
If both fail on one byte, report the stream limit.

The engines accept up to 1,048,576 bytes per line and 268,435,456 bytes per stream.
Check UTF-8 before skipping blank lines.
Count up to 200,000 nonblank messages before parsing JSON.
Dispatch an unterminated last line at the end of the stream.

## Alternatives

A fixed buffer size still lets a short read change the outcome.
Waiting for a whole line before charging the stream delays failure on unbounded input.

## Consequences

Readers can charge whole chunks by comparing the remaining budgets.
Replies already written survive a limit failure.

## Confirmation

Vary the read boundaries across both limits.
Check ties, line endings, invalid UTF-8 and a final line without LF.
