<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Require evidence of one jukugo ruby group before refusing a break

## Context

Appendix C.2 note 8 distinguishes one base and its reading from consecutive groups.
Some representations use optional group identifiers.

## Decision

Refuse a break on the basis of group identity only when both occurrences belong to the same declared group.
A pair of missing identifiers or a single missing identifier leaves the boundary open to other break rules.

## Alternatives

Direct equality of optional values would treat two missing identifiers as a single indivisible group.

## Consequences

The Rust API uses paired base and annotation ranges.
Each run keeps its base text together and identifies the reading that travels with it.
Other restrictions can still prevent a break between runs.

## Confirmation

Compare equal, different, absent, and mixed identifiers in representations that use them.
For the Rust API, compare a break inside a base range with one at the boundary between runs.

[Full reading](../readings/jukugo-ruby-unset-group.md)
