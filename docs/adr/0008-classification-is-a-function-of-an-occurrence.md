---
date: 2026-08-05
status: accepted
---

# Classify each occurrence in context

## Context

Appendix A lists ordered pairs and assigns more than one class to some code points.

## Decision

Match a validated cluster, including a listed pair, after applying only the captured folds.
Narrow candidates by `Frame`, `ClusterRole`, and `WritingMode`.
Use the selected policy for any remaining ambiguity.

## Alternatives

A code point lookup alone would give the same answer for distinct uses of a character.

## Consequences

Callers supply the context they know.
Traces and conformance results preserve the rule behind each classification.

## Confirmation

Test the same key in different roles and compare a listed pair with its first scalar.
Revisit the inputs if two uses require different classes under identical context.
