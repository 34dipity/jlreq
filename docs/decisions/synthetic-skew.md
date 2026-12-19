<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Keep synthetic slant out of line measurement

## Context

Section 2.1.2 measures frames.
A font match can request a synthetic slant inside a frame.

## Decision

Pass the angle to the renderer without changing composition.
Quantize degrees to the nearest 1/64, rounding half units away from zero.
Reject nonfinite input and any stored angle outside the open interval from −90 to 90 degrees.

## Alternatives

Clamping a near-vertical angle would hide a request outside the representation.

## Consequences

Valid stored values range from −5,759 through 5,759 units.
Font synthesis can change the outline while advances and breaks stay fixed.

## Confirmation

Compare layouts with and without skew and check both signs of the rounding boundary.
Revisit measurement if JLReq specifies a slanted advance.

[Full reading](../readings/synthetic-skew.md)
