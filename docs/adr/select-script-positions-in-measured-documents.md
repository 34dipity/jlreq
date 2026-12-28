---
date: 2026-12-16
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Select script positions in measured documents

## Context

[JLReq §3.7.1](https://www.w3.org/TR/2020/NOTE-jlreq-20200811/#superscripts_and_superscripts) groups superscripts and subscripts with their base.
[ADR 0027](0027-the-layout-is-the-editor-surface.md) added a position to the public API.
The paragraph protocol can express only a superscript.

## Decision

The [proposal for separate protocol names](name-the-conformance-protocols-after-their-requests.md) replaces only the document protocol name.

In `jlreq.conformance/2`, a script accepts the optional `position` field from the replay format.
Its values are `superscript` and `subscript`.
Omission selects `superscript`.
Keep the paragraph protocol and the fields of every other construct closed.

## Alternatives

Keeping the current format would prevent comparison of subscript placement.
A separate construct kind would give the same character class two names and change the nine kinds shared by both formats.

## Consequences

A 300-unit subscript follows a 1000-unit base.
A superscript of equal size precedes the base.
Both line boxes measure 1300 units.
Each reader must distinguish document scripts from paragraph scripts.
Only the superscript adds a leading offset on the [page grid](keep-script-bands-outside-page-cells.md).

Revisit the field if the replay format adds numeric offsets.

## Confirmation

Compare both axes, continuous and paginated lines, mixed marks and invalid field placements across all four engines.
