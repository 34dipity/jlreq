<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Remove space already present in a punctuation frame

## Context

A caller may supply a full-em box for punctuation that §3.1.2 treats as half-width.
The box then includes space that the rule can add again.

## Decision

Subtract the included component from the declared frame.
Record the cluster, amount, side, and source in `Line::trims` as specified by [ADR 0017](../adr/0017-normalized-line-geometry.md).

## Alternatives

Keeping the full advance and adding the table component could double the space at every such punctuation mark.

## Consequences

The normalized geometry can match a half-width input.
A contradictory advance must fail before placement.

## Confirmation

Compare the paired frame cases and inspect the trim entries.
Revisit the rule if equivalent measurements give different placements.

[Full reading](../readings/frame-normalization.md)
