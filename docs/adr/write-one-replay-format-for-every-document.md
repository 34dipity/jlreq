---
date: 2026-12-27
status: proposed
---

<!-- SPDX-FileCopyrightText: 2026 jlreq contributors -->
<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->

# Write one replay format for every document

## Context

A [page grid](replay-page-grids-and-document-references.md) describes the line measure through its columns.
A continuous layout states the measure directly.
Both use the same document builder.
The defaults in [ADR 0053](0053-complete-font-state-in-replay-identities.md) can select a different font when a report omits its primary face.

## Decision

Use `replay::write` and `jlreq.replay/1` for both layouts.
Record the grid or the measure.
Require the primary flag, fallback rank, emboldening flag, and skew on each face.
Omit variations only when the list is empty.

## Alternatives

Two headers let a reader decline a page grid before parsing it.
Each record then needs a rule about which headers accept it.

## Consequences

Saved page reports need the shared header.
Recapture missing face settings from the original library.
The change follows the breaking release rule in [ADR 0012](0012-outcome-and-detail-compatibility.md).

## Confirmation

Run the [page](../../crates/jlreq/tests/document_pages.rs) and [font](../../crates/jlreq/tests/replay.rs) tests.
Reconsider the format when a reader needs a different document model.
