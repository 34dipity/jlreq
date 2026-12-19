<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Keep annotations inside their own line

## Context

JLReq §3.3.4 places ruby relative to the base but leaves the line box boundary open.

## Decision

Reserve space for the leading annotation, body, and opposite annotation in that order from the line origin.
Move the body by the leading reservation.

## Alternatives

Putting the leading annotation outside the box would require the preceding line to know what follows.

## Consequences

A bare line can precede an annotated line without losing any space to the next reading.

## Confirmation

Check the [two-line example](../design/annotation-reservation.md) and compare every annotation with other line boxes.
Revisit the boundary if the standard assigns that space to the adjacent line.

[Full reading](../readings/annotation-inside-the-line-box.md)
