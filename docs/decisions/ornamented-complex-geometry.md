<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Center ornaments on their assigned advances

## Context

Sections 3.3.9 and 3.7.1 name centers without saying how a following space affects them.

## Decision

Center an emphasis mark on the advance that the line assigns to its base, including spacing.
Treat each emphasis base as a separate complex.
Treat the entire §3.7.1 construct as one complex and center its annotation over it.

## Alternatives

An em-box center would miss the effect of a quarter em after a cl-21 base.

## Consequences

The quarter em moves the mark by one eighth of an em.
A longer §3.7.1 annotation can extend on both sides without opening the line.

## Confirmation

Compare a cl-21 base before an ideograph with a base without following space.
Revisit the center if the standard specifies the em box.

[Full reading](../readings/ornamented-complex-geometry.md)
