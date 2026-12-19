<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Prevent reduction before the first visible character

## Context

A collapsed leading space contributes no width that the line can give back.

## Decision

Remove the following boundary from expansion and reduction after a leading Western word space or a carried sentence-final ideographic space.
Preserve opening bracket indentation after a Western space.
Clamp pattern ③ at zero.

## Alternatives

Giving the reduction pass the original width could push the next item behind the origin.

## Consequences

A line that still exceeds the measure remains overfull.
[ADR 0032](../adr/0032-a-forced-break-leaves-a-line-that-under-reports-itself.md) records the forced-break example.

## Confirmation

Check the first visible position at narrow measures.
Revisit the boundary if a rule gives a collapsed leading space a positive advance.

[Full reading](../readings/nothing-before-the-line-head.md)
