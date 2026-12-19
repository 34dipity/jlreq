# Weight short lines by paragraph policy

## Context

JLReq §3.8.1 distinguishes lines that should reach the measure from the last line.
It gives no numeric preference for a whole paragraph.

## Decision

Count the square of the last line's shortfall once.
Multiply the same term on other lines by 100 for `least-adjustment` or 200 for `even-texture`.
Use the former by default.

## Alternatives

Equal weights could favor a longer last line at the cost of visibly loose text elsewhere.

## Consequences

The higher weight can change a break even when all candidate lines are legal.
Both policies prefer successful reduction to expansion.

## Confirmation

Compare the same paragraph under both policies.
Reconsider the weights if JLReq defines an explicit paragraph cost.

[Full reading](../readings/adjustment-preference.md)
