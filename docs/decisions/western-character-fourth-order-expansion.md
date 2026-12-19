<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Make expansion between Western characters a policy choice

## Context

Table 6 leaves the cl-27 pair blank.
Appendix E.2 note 11 permits an implementation choice at the fourth stage.

## Decision

Keep the boundary closed under `adjustment.expansion_order = jis`.
Under `implementation`, include it among the fourth-stage sites with equal distribution.

## Alternatives

Always opening the pair would change the spacing of words for callers using the table order.

## Consequences

The choice affects the cl-27 pair alone.
Earlier stages and the other Table 6 cells keep their behavior.

## Confirmation

Switch the policy for two adjacent Western characters on a line with spare room.
Revisit the choice if §3.8.4 resolves the difference.

[Full reading](../readings/western-character-fourth-order-expansion.md)
