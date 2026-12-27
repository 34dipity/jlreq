---
date: 2026-12-14
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->


# Replay the page grid and document references

## Context

A continuous line measure omits the columns and reading order of a physical page.
[ADR 0053](0053-complete-font-state-in-replay-identities.md) records the faces needed to shape the document.

The [proposal for one replay format](write-one-replay-format-for-every-document.md) replaces the two headers and the separate document writer.

## Decision

Read both replay formats through the same document builder.
Interpret `jlreq.replay/1` as continuous text.
Preserve its encoding for callers of `write` with a representable continuous document.
Use `jlreq.replay/2` for page settings and identified blocks.
Provide `write_document` to request the document format for any input.

Record either the line measure or the character count, line count, column count, and column gap.
Keep font size and line gap in the shared options.
Store all dimensions in units of 1/64.
Resolve references during reconstruction.
Derive the [page coordinates](use-page-coordinates-for-drawing-and-editing.md) during layout.

## Alternatives

Recording both the grid and its derived measure admits inconsistent combinations.

## Consequences

Earlier readers reject document bundles by version.
Continuous layouts keep their source bytes.

## Confirmation

Read the saved inputs and compare the reconstructed layouts.
Reject conflicting or incomplete grid settings.
