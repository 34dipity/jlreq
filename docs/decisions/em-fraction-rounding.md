<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Round a declared ruby proportion twice

## Context

Section 3.3.3 gives proportions without fixing a pixel grid.
The caller can supply a binary32 scale and an integer base em.

## Decision

For input `v`, store `n = max(1, floor(720 × v + 1/2))` using the exact input value.
For base `E`, resolve to `max(1, floor(E × n / 720 + 1/2))`.
Round ties upward on each axis.

## Alternatives

Truncation would turn a half of 65 into 32 and could erase a small reading.

## Consequences

The result stays positive.
A ruby scale uses a different rule from the independent spacing ceilings in [ADR 0007](../adr/0007-two-scalars-and-the-fixed-point-unit.md).

## Confirmation

Check a base of 65 with a half scale and expect 33.
Revisit rounding if the specification fixes a different grid.

[Full reading](../readings/em-fraction-rounding.md)
