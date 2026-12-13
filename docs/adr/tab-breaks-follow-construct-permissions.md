---
date: 2026-12-13
status: proposed
---

<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Tab breaks follow construct permissions

## Context

[Tab correspondence](../decisions/tab-line-correspondence.md) treats every construct as indivisible.
The [break rules](../decisions/construct-break-refusal.md) let emphasis span a line break.
JLReq §3.6.3 puts the target on the next line when the line runs out of stops.

## Decision

At a line tab, offer a break if every enclosing construct permits the boundary.
An emphasis run alone never blocks the break.
A tab on a subline keeps its shaped advance.

## Alternatives

Keeping every annotated tab on its line avoids splitting annotations but can leave a target past its last stop.
Breaking at every tab can split a ruby base.

## Consequences

A break may divide an emphasis run.
Each line must place its own marks with the original construct index.

## Confirmation

Test a tab after one emphasized character with the sole stop behind the cursor.
Check both lines and their marks.
Revisit the choice if JLReq specifies a different rule for tabs inside annotations.
