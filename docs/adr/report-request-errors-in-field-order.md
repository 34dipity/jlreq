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

Readers report different messages for an empty identifier.
Reporting the first key encountered also makes the error depend on object order.

## Decision

After the [JSON checks](check-json-syntax-before-object-keys.md), inspect the envelope in a fixed order.
Check the object, protocol version, specification revision, identifier, request presence and object type, extra fields, then the pairing of suite metadata.
Report the input line and a fixed message for the first failed check.
Omit the rejected value from the diagnostic.

Preserve the Rust reader's support for complete suite records.
The runner continues to remove both metadata fields before invoking an engine.
Validate request fields before resolving document references.
Keep the named input error for a measured cluster that covers more than one Appendix A key.

## Alternatives

Using the host parser's message exposes key order and runtime versions.
One message for every error hides which field to correct.

## Consequences

The diagnostic order is a protocol choice.
Changing it requires an explicit compatibility decision.

## Confirmation

Combine two bad fields in both orders and preserve the preceding response.
Swap each adjacent check and require a failing example.
