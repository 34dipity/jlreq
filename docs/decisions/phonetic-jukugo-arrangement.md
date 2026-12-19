<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Place jukugo readings forward before moving them back

## Context

Appendix F.2 describes a preferred arrangement before the compound expands.

## Decision

Start each reading at its base head.
Give it forward room up to its permitted overhang.
Keep it clear of the preceding reading and move it back only as far as later readings require.
Use the [Appendix F.3 total](ruby-distribution-and-rounding.md) only when no permitted arrangement fits.

## Alternatives

Centering each run independently would use backward room while forward room remains.

## Consequences

The reading order constrains each placement.
A sequence that fits uses the existing compound width.

## Confirmation

Test two competing runs with and without spare forward room.
Revisit the order if an example in Appendix F.2 uses backward overhang first.

[Full reading](../readings/phonetic-jukugo-arrangement.md)
