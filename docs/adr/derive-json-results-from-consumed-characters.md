---
date: 2026-12-15
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Derive JSON results from consumed characters

## Context

The [guard proofs](extract-input-decisions-from-engine-entry-points.md) compare messages given the same syntax result.
A reader can consume a different suffix or decode a different name.

## Decision

Give the [JSON grammar](https://www.rfc-editor.org/rfc/rfc8259.html#section-2) total operations on a list of Unicode scalar values.
Return a value and the unused suffix on success.
Use structural recursion on the remaining input or a bound justified by consumption.
Keep repeated keys and numbers outside the protocol range until the complete text parses.

Derive a program from each reader.
Match the resolved calls, delimiters, ranges, alternatives, and continuation positions.
Prove the translations agree on both errors and successful results.
Keep downstream checks explicit until the four translations reach the output.

## Alternatives

A token stream as input would leave escape handling and number boundaries open.

## Consequences

A new parsing idiom needs a translation.
Reconsider if an implementation accepts ambiguous alternatives.

## Confirmation

Change a character range, delimiter, or suffix.
Reject stale bindings and require a proof failure for translated changes.
