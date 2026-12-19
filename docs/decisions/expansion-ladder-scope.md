<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Limit the Japanese and Latin expansion ceiling to its two cells

## Context

Section 3.8.4 groups different class pairs into one stage.
The Japanese and Latin ceiling has a narrower scope.

## Decision

Apply `adjustment.japanese_latin_expansion_ceiling` only to cl-19 next to cl-27 in either order.
Keep the half-em limit at the other sixteen second-stage cells.
The fourth step redistributes the second and third stages and residual cells without the earlier ceilings.

## Alternatives

Applying the selected ceiling to the whole stage would change unrelated Table 6 boundaries.

## Consequences

A Western word space participates in the last step only when Table 6 also gives it residual capacity.

## Confirmation

Compare both class orders and an unrelated cell under `rigid`.
Revisit the scope if §3.8.4 explicitly extends the ceiling.

[Full reading](../readings/expansion-ladder-scope.md)
