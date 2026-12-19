---
date: 2026-08-05
status: accepted
---

# Generate specification data and verify transcribed cells

## Context

The dated JLReq HTML exposes Appendix A as structured data.
The spacing matrices require transcription from separate tables.

## Decision

Generate structured data from the pinned HTML and Unicode sources.
Enter each matrix cell twice, record its source, and check the cross-table invariants.
Give each known defect its own entry.

## Alternatives

Independent entry costs more than a single transcription but exposes conflicting readings of a cell.

## Consequences

A changed source or corrected defect requires review.
The [generation process](../design/generation.md) separates captured cells from derived output.

## Confirmation

Run `just derive-check`, `just generate-check`, and `just attest`.
Switch to direct generation if the publisher supplies structured matrices.
