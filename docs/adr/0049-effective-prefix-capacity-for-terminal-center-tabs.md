---
date: 2026-10-15
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Limit prefix expansion before a terminal centered tab

## Context

The last field may lack enough space to justify a line even when the preceding field has room.

## Decision

Prefer the smallest legal suffix response.
If the suffix falls short, use eligible space in the immediately preceding field.
For cursor `C` and selected stop `S`, cap total prefix growth at `S-C-1` across all stages.
Preserve prior exclusions.

## Alternatives

Reselecting the stop after expansion could erase the measured gain.
Padding would introduce a space without a legal site.

## Consequences

Prefix and suffix allocations stay disjoint.
The line can remain short when [eligible capacity](../design/center-tab-capacity.md) runs out.

## Confirmation

Test both parities, exact stop boundaries, and an ineligible preceding field.
Revisit the quota if the stop selector changes.
