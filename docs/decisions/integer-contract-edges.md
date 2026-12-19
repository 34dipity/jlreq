<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Apply integer limits at the reporting boundary

## Context

An individual step can fit in a signed 32-bit integer even when the sum for a whole line exceeds the limit.

## Decision

Require every exact step and each construct's own extent to fit within `2^31 − 1`.
Compute admitted layouts with wide intermediate values.
Clamp each reported result to its output range.

## Alternatives

Clamping the running sum could lose an excess that a later subtraction would have removed.

## Consequences

A reported coordinate can reach a limit even when the underlying geometry continues.
A step outside the admitted domain has no promised result under the reading.

## Confirmation

Test a long line of individually valid steps and a single step beyond the bound.
Revisit the domain if the protocol adds a numeric refusal.

[Full reading](../readings/integer-contract-edges.md)
