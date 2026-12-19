<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Open both sides of an inserted jidori space

## Context

The English and Japanese texts of §3.7.3 differ on spacing beside an inserted space.

## Decision

Follow the English passage.
Treat a Western word space or ideographic space as an ordinary member and give both neighboring boundaries the same share as other open boundaries.

## Alternatives

Closing the two boundaries would concentrate the extra space elsewhere in the run.

## Consequences

The interpretation affects both cl-26 and cl-14.
The language discrepancy remains visible in the detailed reading.

## Confirmation

Compare a run with one inserted space in each class.
Revisit the choice if a correction reconciles the two texts.

[Full reading](../readings/jidori-inserted-space-locale-split.md)
