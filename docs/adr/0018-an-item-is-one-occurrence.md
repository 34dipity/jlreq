# ADR-0018: shaped clusters form a validated partition

- Status: accepted and implemented
- Date: 2026-08-06

## Context

Classification is unsound when a shaped cluster splits an Appendix A pair or a non-proportional cluster covers unrelated keys.
Gaps, overlaps, invalid UTF-8 boundaries, and negative advances are likewise invalid input rather than composition states.

## Decision

`ShapedText::new` requires clusters to cover the source exactly once in source order on UTF-8 boundaries.
It rejects empty or out-of-range clusters, negative advances, and non-proportional clusters covering multiple Appendix A keys.
Paragraph breaks and construct boundaries may occur only at validated cluster boundaries and may not split an Appendix A pair.

Proportional multi-code-point clusters remain valid because shaping may form Western ligatures whose interior has no layout boundary.

## Consequences

Every accepted cluster is one indivisible classification and composition occurrence.
Downstream phases operate on validated structure rather than repeating range checks.
