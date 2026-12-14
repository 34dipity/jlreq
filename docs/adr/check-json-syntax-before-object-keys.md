---
date: 2026-12-14
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->


# Check JSON syntax before object keys

## Context

Readers can encounter a repeated name before a syntax error.
The order of discovery depends on when the reader builds its objects.

## Decision

Check the complete [JSON text](https://www.rfc-editor.org/rfc/rfc8259.html#section-2) first.
Keep the Rust reader's limit of 127 open objects and arrays and require paired surrogate escapes.
Check repeated names within each object after decoding every escape.
Then check the integer spelling and range, including signed zero as zero.
Use the input line number and a stable diagnostic for each step.

[Object name uniqueness](https://www.rfc-editor.org/rfc/rfc8259.html#section-4) is a recommendation that the protocol requires.
The [parser limits](https://www.rfc-editor.org/rfc/rfc8259.html#section-9) belong to the project.

## Alternatives

Rejecting a repeated name while reading its value can hide a missing delimiter.
Printing a library diagnostic makes the result depend on the runtime version.

## Consequences

A reader may collect errors while parsing and select one after the complete value.

## Confirmation

Compare escaped and literal names in sibling and nested objects.
Combine duplicates with malformed suffixes, fractional values, and invalid references.
