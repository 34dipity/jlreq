---
date: 2026-12-15
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->


# Report request errors in field order

## Context

Host diagnostics vary by parser and input key order.

## Decision

After [JSON validation](check-json-syntax-before-object-keys.md), check object type, protocol, revision, identifier, request presence and type, extra fields, then metadata pairing.
Report the first failure with its line number and fixed message.
Omit rejected values.

Accept complete suite records.
The runner strips metadata.
Check rules and recorded responses before blocks.
Compare the grid using page settings and writing mode.
Without a page, require a null grid.
If dimensions are unavailable, check response shape and defer request errors.

Check fields before references.
Keep the named error for a measured cluster covering more than one Appendix A key.

## Alternatives

One error hides the failing field.
Reading blocks first masks grid mismatches.

## Consequences

Reordering diagnostics affects compatibility.

## Confirmation

Reverse two invalid fields and preserve earlier responses.
Reject swaps of adjacent checks.
Combine missing blocks with a grid mismatch.
