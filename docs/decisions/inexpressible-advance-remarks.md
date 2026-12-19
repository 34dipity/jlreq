<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Exclude an entry with an unavailable width

## Context

An Appendix A remark can require a width that the paragraph protocol can't express.

## Decision

Exclude a listing if its only condition names an unavailable advance.
Keep other listings for the same key.
A proportional `U+2010` takes cl-27.
A Western space can keep its unqualified cl-26 listing.

## Alternatives

Discarding the remark alone would turn a conditional match into an unconditional one.

## Consequences

The frame vocabulary limits which listings a caller can reach.
The underlying Appendix A entries stay intact.

## Confirmation

Compare the Western space and hyphen across the available frames.
Revisit the exclusions when the protocol can declare quarter-em or third-em advances.

[Full reading](../readings/inexpressible-advance-remarks.md)
