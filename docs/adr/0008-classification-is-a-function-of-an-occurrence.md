# ADR-0008: classify occurrences, not code points

- Status: accepted and implemented
- Date: 2026-08-05

## Context

Appendix A assigns some code points to multiple classes, contains ordered pairs, and qualifies entries by use and metrics frame.
No total `char -> class` function can represent those facts.

## Decision

Classification consumes one validated shaped cluster together with its `Frame`, optional `ClusterRole`, and `WritingMode`.
Appendix A pairs are matched as pairs, and only the captured wide/narrow folds are applied.
Frame, role, and mode narrow the generated candidate set before a policy resolves any remaining ambiguity.

Every answer retains rule provenance in the trace and conformance surface.

## Consequences

The caller supplies semantic facts it already owns instead of the library guessing from an advance.
Classification policy is explicit and testable across every engine.
