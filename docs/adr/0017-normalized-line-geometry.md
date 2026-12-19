---
date: 2026-08-06
status: accepted
---

# Normalize full-em punctuation before placement

## Context

JLReq §3.1.2 treats five punctuation classes as half-width.
A full-em measurement can already include the conditional space.

## Decision

Remove included space from `Frame::FullEm` and record the cluster, side, amount, and rule in `Line::trims`.
Report `layout.frame-contradicts-advance` if the frame can't hold the space.
Keep placements at the supplied drawing origins.

## Alternatives

Adding spacing to every full-em measurement would count the same space twice.

## Consequences

A trim adds no place to stretch or shrink the line.
Line extent includes realized trailing space and excludes hanging punctuation.

## Confirmation

Compare paired full-em and normalized cases with `just conform`.
Revisit normalization if equivalent inputs yield different line geometry beyond trims and frame metadata.
