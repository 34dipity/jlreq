<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Require a declared group to prohibit a jukugo break

## Context

Appendix C.2 note 8 distinguishes one base and its reading from consecutive groups.
A caller can omit a group identifier.

## Decision

Refuse the boundary on group identity only if both occurrences have the same declared `GroupId`.
Treat two absent identifiers and one absent identifier as insufficient evidence of a shared unit.

## Alternatives

Comparing optional values directly would make two missing identifiers a single indivisible group.

## Consequences

An unknown group leaves the opportunity open under the note.
Other restrictions can still prevent the break.

## Confirmation

Compare equal, different, absent, and mixed identifiers.
Revisit the rule if the caller can identify base and reading roles directly.

[Full reading](../readings/jukugo-ruby-unset-group.md)
