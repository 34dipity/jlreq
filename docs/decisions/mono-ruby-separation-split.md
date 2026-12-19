<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Share the excess width of mono ruby between its boundaries

## Context

Section 3.3.8 prevents a reading from extending over a neighboring ideograph.
It leaves the split of extra width open.

## Decision

Divide the positive excess of reading extent over base advance into two equal shares under the selected rounding policy.
Apply a share only beside cl-19.
At a shared boundary use the larger of the two claims.

## Alternatives

Summing both claims would reserve the same separating space twice.

## Consequences

Both alignment modes use the same split.
A missing neighbor introduces no separation site.

## Confirmation

Compare two neighboring readings with odd excesses and reverse the rounding policy.
Revisit the split if a later rule names a specific side.

[Full reading](../readings/mono-ruby-separation-split.md)
