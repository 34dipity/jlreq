<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# ADR-0043: Line bidi levels and lane ownership

- Status: proposed
- Date: 2026-10-13
- Partly supersedes the innermost-unit qualification in [ADR 0031](0031-a-line-reserves-annotation-space-on-the-wrong-side.md).

## Context

Paragraph bidi levels are the shaping input, but completed lines need UAX #9 rule L1 before rule L2.
The facade previously reordered the paragraph levels directly and retained them in glyph metadata.
A wrapped space in the Hebrew string `"\u{05d0}\u{05d1} \u{05d2}\u{05d3}"` consequently had level 1 under an explicit left-to-right paragraph where L1 requires level 0.
The wrong parity also changed its visual position and caret edges.

An outer warichu or furiwake has lane geometry even when a nested construct owns a glyph's public attribution.
Grouping only the innermost construct split those lanes into separate bidi units.
The same attribution comparison then prevented their backward cursor restart.
Annotations also retained the core's logical inline positions after their base cells moved into visual order.

## Decision

The facade retains the native paragraph analysis with its source in [ParagraphLevels](../../crates/jlreq/src/engine/bidi.rs).
It checks source identity once before mapping the paragraph.
Each completed line becomes a checked UTF-8 view of the existing classes and levels.
The native `unicode-bidi` L1 operation receives that view with the original paragraph level.
It copies only the line's data and does not analyze the paragraph again.
Annotation slices use the same operation on their own retained source.

The reset levels drive L2, glyph metadata, and cluster direction.
Cells retain the native `Level` type rather than an unchecked byte that could fall back to level 0.
Visual units carry their first level and geometry owner directly.
Missing native output indices fail with `bidi.invalid-state` rather than dropping cells.

The outermost covering lane construct is the private geometry owner for lane restarts.
The bidi unit owner separately identifies the widest covering structural span.
Warichu, furiwake, tate-chu-yoko, jidori and formula ranges are candidates, as are the actual base spans produced for ruby, reference marks and scripts.
Formula's completed line fragment remains an object even where the core permits operator-adjacent breaks.
Emphasis alone creates no bidi object and preserves plain text's internal L2 ordering.
Public glyph attribution remains the innermost construct.
The core's additive `Attachment::base_range()` getter exposes compulsory producer provenance.
Ruby records a separate run, whole grouped reading, or phonetic run's actual paragraph-byte base.
Repeated emphasis records each base placement, and reference marks and scripts record their declared base.
Mapped anchors translate each actual span's logical coordinate minimum to its visual minimum.
Annotation glyphs retain that actual base in their document source ranges and retain the whole construct ordinal separately.
The verifier rejects empty, uncovered, or split-cluster base provenance.
The attachments of one construct and actual base form one annotation reading.
Their individually checked ranges are joined before L1, and internal L2 reuses the cell mapper with the core's placement gaps.
An internal RTL space therefore keeps its reading level rather than becoming the tail of an isolated cluster.
Repeated emphasis marks remain independent readings.
The existing builder admits paragraph separators in annotations, and the SDK's `ParagraphBidiInfo` explicitly treats such input as one inference context rather than splitting it into paragraphs.
The native witnesses retain that input domain under `Auto` and both writing modes; annotations remain inline streams without separate layout paragraphs.

## Alternatives

Calling the whole-paragraph `reordered_levels` method for every line copies the paragraph for every line.
Recomputing bidi from each line loses paragraph and isolate context.
Replacing public attribution with the outermost construct loses the nested construct an editor needs to select.
Changing only the bidi grouping leaves the lane-restart comparison wrong.

## Assurance and trust

The [native Kani harnesses](../../crates/jlreq/src/engine/bidi/kani_laws.rs) check the complete machine-integer domains of line validation, relative level selection, cluster coverage, covering-owner replacement, coordinate-minimum selection, and reading-range union.
The [core base-validation harness](../../crates/jlreq-core/src/verify/kani_laws.rs) checks the complete machine-integer and boundary-flag domains of the provenance guard.
Changed range and owner comparisons must fail their named assertions before restored proofs pass.
The SDK's character classification and L1/L2 semantics remain external assumptions under the pinned `unicode-bidi` release.
Its reorder operation's permutation contract and the standard library's UTF-8 boundary, checked-slice, clone, and coordinate-order contracts are trusted.
These scalar proofs do not verify the SDK or allocator implementations.
Native view comparisons, malformed-data checks, and [public regressions](../../crates/jlreq/tests/bidi_lines.rs) exercise that boundary.
The regressions include both base directions, both writing modes, separators, isolate tails, retained controls, caret edges, nested lanes, all non-lane structural families, separate ruby readings, and emphasis-only text.
Actual producer fixtures cover grouped, mono, separate jukugo, and phonetic jukugo provenance and malformed base ranges.
The existing Lean vectors check the L2 grouping over the model's opaque owner identifiers.
Their raw-byte model inputs are normalized to native `Level` values; production accepts the native type directly.
These checks do not prove arbitrary-length ownership traversal or complete engine equivalence.

## Consequences

Shaping still uses paragraph analysis, while completed geometry uses line-reset levels.
One retained source copy and line-sized temporary vectors make the native L1 stage linear in the paragraph bytes across its lines.
Ownership and anchor lookup still traverse structural ranges and placements, and these proofs do not establish an arbitrary-length complexity bound for those traversals.
Nested lane geometry and annotation anchors now remain attached to their visual base cells.
The level chosen for an atomic unit remains its first cell's level.
This decision does not replace typed constructs with neutral U+FFFC objects before paragraph analysis.
