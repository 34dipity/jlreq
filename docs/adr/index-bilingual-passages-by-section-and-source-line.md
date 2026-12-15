---
date: 2026-12-15
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->


# Index bilingual passages by section and source line

## Context

A section can state alternatives in list items, notes, tables, and figure captions.
The [line rules](0013-rules-are-addressed-by-specification-address.md) quote a lead paragraph.
[Section 3.6.1](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#usage_of_tab_setting) includes a note in English alone.

## Decision

Generate a passage index from the pinned [JLReq text](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/).
Keep rendered section addresses for chapters 2 through 4 and appendices A through F.
Record source lines, list and note anchors, tables, and numbered figures.
Pair translations within their containers.
Preserve shared examples and the English citation.

Use the index to locate premises.
Keep judgments about requirements, permitted alternatives, and defaults in the readings and proofs.
Keep the line case inventory stable.

## Alternatives

Counting each paragraph as a rule assigns standing to examples.
Pairing by position across sections can hide a lost translation.

## Consequences

Line numbers apply to one snapshot.
Regeneration exposes movement and changes in scope.

## Confirmation

Reject missing locales, missing items, and altered figure numbers.
Check the passage for each page subsection.
