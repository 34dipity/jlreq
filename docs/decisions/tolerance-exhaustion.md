# Distinguish the historical tolerance fallback from the current search

## Context

A previous search discarded lines that exceeded a caller's tolerance.
The paragraph end could become unreachable.

## Decision

The historical implementation retried without the threshold only if the restricted search found no complete path.
The [current scoring policy](line-break-cost.md) considers every legal arrangement without a tolerance cutoff.

## Alternatives

Returning the first legal arrangement on failure would have abandoned the requested optimization.

## Consequences

A historical trace can contain two passes for tolerance.
A current search never needs a retry for that reason.

## Confirmation

Compare a paragraph in which every path includes an expensive line.
Revisit fallback behavior if the API introduces a quality threshold.

[Full reading](../readings/tolerance-exhaustion.md)
