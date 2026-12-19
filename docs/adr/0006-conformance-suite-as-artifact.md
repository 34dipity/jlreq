---
date: 2026-08-05
status: accepted
---

# Publish conformance cases with specification references

## Context

An internal Rust test gives another implementation no portable way to reproduce a disagreement.

## Decision

Ship cases with `jlreq-conformance`.
Each case names the JLReq section and provides input and expected observations.
Record permitted alternatives and explain disagreements with other implementations.

## Alternatives

Private fixtures simplify internal changes but require each engine to reconstruct the test inputs.

## Consequences

Every engine can answer the same request.
Changing an expected result requires a review of the cited passage.

## Confirmation

Run `just conform` and the [reference comparisons](../design/conformance.md).
Extend the protocol if a rule requires an observation that a case can't express.
