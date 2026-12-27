---
date: 2026-12-28
status: proposed
---

<!-- SPDX-FileCopyrightText: 2026 jlreq contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Name the conformance protocols after their requests

## Context

[Paragraph](../../crates/jlreq-conformance/protocol.schema.json) and [document](../../crates/jlreq-conformance/document.schema.json) requests use different fields.
Consecutive version numbers suggest that a document replaces a paragraph.
The [runner](../../crates/jlreq-conformance/src/runner/suite.rs) can send both to one engine in either order.

## Decision

Give the paragraph protocol the name `jlreq.conformance.paragraph/1`.
Give the document protocol the name `jlreq.conformance.document/1`.
Version each family independently.
Keep `spec` for the JLReq edition and Unicode data.
Require the response to repeat the request protocol and identifier.

The names replace the ones in [ADR 0023](0023-the-project-is-named-jlreq.md), [block identity](preserve-block-identity-across-page-breaks.md), and [script placement](select-script-positions-in-measured-documents.md).
Keep the schema identifiers and the meaning of each field.

## Alternatives

Keeping the numbers avoids migration but obscures which request each number selects.
A discriminator inside the request would force engines to read the body before dispatch.

## Consequences

Update stored suites and engines together.
The engines reject both former names as unsupported protocols.
A paragraph engine can identify an unsupported document from its envelope.

## Confirmation

Send both families in either order.
Reject unknown versions, mismatched bodies, and replies with the wrong family.
Reconsider the split if both requests share one structure.
