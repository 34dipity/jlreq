---
date: 2026-08-06
status: accepted
---

# Keep annotation text in a second stream

## Context

Ruby and other annotations have their own characters and advances.
Inserting them into the base string changes its byte ranges.

## Decision

Give each annotation its own measured `Text` in reading order.
Identify its base by a range in the annotated stream.
A construct over existing text references that stream directly.

## Alternatives

Interleaving annotation characters with the base would require a second index mapping for every break and hit test.

## Consequences

A base and its annotation can use distinct measurements.
Their pairing must survive line splitting and replay.

## Confirmation

Check the base ranges and annotation streams in conformance cases.
Revisit the model if an annotation needs a discontinuous base.
