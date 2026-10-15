# ADR-0017: compose in normalized line geometry

- Status: accepted and implemented
- Date: 2026-08-06

## Context

JLReq §3.1.2 treats five punctuation classes as half-width and supplies conditional space around them.
A caller may instead provide a full-em advance that already contains that space.
Adding the space again changes line breaks and extents; silently removing it hides a change to caller data.

## Decision

Composition uses the specification geometry.
For `Frame::FullEm`, the composer removes the included conditional space and records the cluster, amount, side, and rule in `Line::trims`.
A frame that cannot contain the required space produces `layout.frame-contradicts-advance`.

Placements are origins of the glyph boxes described by the caller's advances.
Extent is the normalized distance from the line origin to its end, including realized trailing space and excluding hanging punctuation.
Trailing is the realized conditional space at the line end.

A trim is not a negative space and does not create another adjustment opportunity.
Inline placements and block-axis construct positions remain separate typed coordinates.

The conformance gate pairs equivalent full-em and non-full-em inputs and requires identical normalized geometry apart from reported trims and echoed frames.
It also validates every trim against §3.1.2 or the cited table cell.

## Consequences

The library never changes a caller advance without reporting the exact change.
Renderers retain their own glyph boxes and can reconstruct normalized cells from trims.
