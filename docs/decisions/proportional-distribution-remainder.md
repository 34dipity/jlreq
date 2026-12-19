<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Distribute integer units at a common proportional level

## Context

Sections 3.8.3 and 3.8.4 call for proportional spacing but leave indivisible units open.

## Decision

### The reading

Find a common level for the weights and cap each site at its limit.
Round each share down.
Give leftover units one at a time only to sites with a fractional share, in the order set by `adjustment.remainder`.

## Alternatives

Rounding independently can change the total.
Assigning extra units to exact shares would change a site that needs no rounding.

## Consequences

### Why

Each share stays within its capacity and within one unit of its exact value.
The selected direction decides ties without losing available space.

## Confirmation

Check capped, integral, and fractional sites together with both directions.
Revisit the method if JLReq specifies how to round each share.

[Full reading](../readings/proportional-distribution-remainder.md)
