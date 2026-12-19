---
date: 2026-08-06
status: accepted
---

# Give each layout fact a single source

## Context

Two inputs for the same measurement or policy can disagree before composition begins.

## Decision

Store measurements with the measured object.
Derive constants from specification data and put policy choices in `Style`.
Permit a construct override only where the API defines one.
Compute derived values once.

## Alternatives

Keeping copies close to each consumer would require precedence rules for conflicting values.

## Consequences

Validation checks constraints between different facts.
A new configurable field needs one authoritative source.

## Confirmation

Trace a style answer from its declaration to the public projection with `just api`.
Reconsider a duplicate if callers can vary both values independently.
