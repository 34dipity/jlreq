# Count shaped clusters for a short last line

## Context

Section 3.5.4 defines a short last line without fixing a counting unit or a response to an unreachable threshold.

## Decision

Count shaped clusters, including those in a one-line paragraph.
In the second search charge 51,840,000,000 per missing cluster on the last line after comparing overrun.
Keep the original result when no fitting alternative meets the threshold with the same line count.

## Alternatives

Counting scalars could split a single shaped occurrence.
A flat penalty would erase the difference between shortfalls.

## Consequences

A remaining shortfall produces `layout.widow` with §3.5.4 as its source.
Region flow has separate rules.

## Confirmation

Check one-line paragraphs and the [retry conditions](one-geometry-and-the-widow.md).
Revisit counting if §3.5.4 explicitly excludes a particular cluster class.

[Full reading](../readings/widow-threshold.md)
