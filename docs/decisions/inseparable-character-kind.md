<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Group inseparable marks by family or by member

## Context

Appendix E.2 note 4 permits expansion between different kinds of cl-08 marks without defining a kind.

## Decision

Under `mark-family`, group `U+3033`, `U+3034`, and `U+3035` as parts of the vertical kana repeat mark.
Treat the em dash, horizontal ellipsis, and two dot leader as distinct kinds.
The `member` policy compares individual keys.

## Alternatives

Comparing code points alone would treat different parts of one repeat mark as different kinds.

## Consequences

The policies differ on six ordered pairs.
Identical keys always compare as the same kind.

## Confirmation

Compare all ordered pairs under both answers.
Revisit the grouping if the note enumerates the families.

[Full reading](../readings/inseparable-character-kind.md)
