# Grapheme cells for ligature editing

Status: Proposed.

## Context

A shaped glyph can represent several graphemes.
Using glyph endpoints alone makes visual caret motion skip editable positions and makes a partial selection cover the whole ligature.
Caret motion, direct caret placement, hit testing, and selection must share the same editing geometry.

## Decision

Derive editing cells from adjacent placed glyphs that share a source cluster, writing mode, and bidi level.
Retain composed cells without drawable glyphs, including tabs, at their actual position in the visual stream.
Keep those cells separate from drawable glyphs and preserve their composed advance instead of inferring a gap from neighboring glyphs.
Split multi-grapheme clusters at ICU grapheme boundaries and divide their inline extent evenly in integer layout units.
Reverse the logical ranges for odd bidi levels before assigning physical cells.
Use consecutive fractional boundaries so all cell extents reconstruct the original extent without gaps or duplicated rounding units.
Use this surface for caret placement, visual motion, hit testing, and selection.

## Consequences

Ligatures retain interior grapheme positions in horizontal and vertical layouts.
Combining sequences and emoji graphemes remain single editing cells.
The editing positions are deterministic cell positions, not font-provided GDEF ligature carets or outline measurements.
Using font-provided carets would require a separate font-data contract and supported variation handling.
The [ligature regressions](../../crates/jlreq/tests/caret_ligatures.rs) use real shaped ligatures, include integer remainder cases, and exercise the shared editing operations.
The [tab regressions](../../crates/jlreq/tests/editor_tab_boundaries.rs) cover selection, caret motion, hit testing, bidirectional text, paragraph offsets, and constructs without inventing drawable glyphs.
