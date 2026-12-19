---
status: proposed
---

# Give each grapheme an editing cell within a ligature

## Context

One shaped result can span more than one grapheme.
Moving only between its endpoints skips valid caret positions.

## Decision

Group adjacent placements by cluster, mode, and bidirectional level.
Split the extent at consecutive fractional boundaries for the graphemes that ICU4X identifies and reverse logical ranges at odd levels.
Keep tabs in visual order with their composed advance.

## Alternatives

Font ligature carets could better reflect outlines but would require a variation-aware font contract.

## Consequences

Cells cover the original extent exactly.
Carets, hit testing, visual motion, and selections share those cells.
Combining sequences remain intact.

## Confirmation

Run the [ligature](../../crates/jlreq/tests/caret_ligatures.rs) and [tab](../../crates/jlreq/tests/editor_tab_boundaries.rs) tests.
Revisit the split if an editor needs font-specific positions.
