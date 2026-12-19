<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Distribute ruby space before rounding its boundaries

## Context

### The silence

The ruby rules leave integer division, odd differences, and the treatment of a single base open.

## Decision

### The reading

For one base with a longer reading, use §3.3.5 centering and the lower half of an odd difference.
For a group, keep outer shares as spacing.
In Appendix F.3 find the least total that fits, distribute it to the bases, then split each assignment between boundaries.

## Alternatives

Dividing a compound total directly among the boundaries can place an odd unit on the wrong side.

## Consequences

The selected rounding direction applies at each distribution.
A base at both line edges splits its share as an interior base would.

## Confirmation

Compare one and two bases with odd surplus in both directions.
Revisit the split if §3.3.6 explicitly covers a single base.

[Full reading](../readings/ruby-distribution-and-rounding.md)
