---
date: 2026-12-15
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Read JSON with a bounded Rust cursor

## Context

The visitor omits syntax, escapes, and depth decisions from the [extracted program](extract-input-decisions-from-engine-entry-points.md).

## Decision

Read a decoded line with a cursor over Unicode scalar values.
Consume punctuation in the surrounding array or object.
Pass the remaining depth to each child.
Decode escapes before comparing object names.
Record repeated names and numbers outside the protocol domain until the complete text passes the [syntax checks](check-json-syntax-before-object-keys.md).
Keep the existing value representation.

Validate the Rust syntax tree from the stream entry point.
Use the other three readers as independent implementations.

## Alternatives

Translating the deserializer would require its input adapters, feature choices, and visitor dispatch.
Reconsider if the library supplies a verified parser.

## Consequences

Rust must maintain the [JSON grammar](https://www.rfc-editor.org/rfc/rfc8259.html#section-2).
The runner can report a stable syntax error without library-specific wording.

## Confirmation

Test nested duplicates, surrogate pairs, number boundaries, malformed suffixes, and the depth limit.
Swap the diagnostic guards in a private copy.
Require the changed program to lose the priority theorem.
