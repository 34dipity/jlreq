<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Measure jidori before distributing spare room

## Context

Section 3.7.3 leaves the starting length and the set of solid boundaries open.

## Decision

Measure member advances and their internal Table 1 spacing.
End with the last member's body.
Distribute the positive difference from the declared length only at legal break sites under the selected kinsoku level.

## Alternatives

Using the sum of bare bodies would count existing intercharacter space as spare room.

## Consequences

A wider run keeps its natural width.
A run without an eligible site starts at the leading edge with the unused length after it.

## Confirmation

Compare a solid run with one that permits a break.
Revisit the baseline if §3.7.3 specifies a different initial width.

[Full reading](../readings/jidori-room-and-solid-boundaries.md)
