<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Keep neighboring math tokens solid

## Context

Section 3.7.4 describes an independent formula through the classes on each side of a boundary.

## Decision

Open a quarter em only between a cl-17 symbol and a cl-21, cl-24, or cl-27 operand.
Keep a cl-18 operator solid beside an operand.
Leave every pair of math symbols and operators solid.

## Alternatives

Charging each symbol on both sides would open space between the equals and plus signs in `a=+b`.

## Consequences

With an em of 1,000 and supplied advances of 500, the four advances become 750, 1,000, 1,000, and 500.

## Confirmation

Check that `a=+b` spans 3,250 units.
Revisit the boundary if §3.7.4 assigns a space specifically between cl-17 and cl-18.

[Full reading](../readings/formula-math-token-adjacency.md)
