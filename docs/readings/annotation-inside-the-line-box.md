<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: a line's box holds what the line draws

- Applies to: `jlreq_core::Line`, `jlreq_core::Attachment`, `pipeline::placement`, and the same round of [`engines/ocaml/lib/pipeline.ml`](../../engines/ocaml/lib/pipeline.ml) and [`engines/racket/compose.rkt`](../../engines/racket/compose.rkt)
- Standing: `Unstated`
- JLReq: §3.3.4, §3.3.9, §3.7.1; [ADR 0029](../adr/0029-the-coordinate-system-is-a-contract.md),
  [ADR 0031](../adr/0031-a-line-reserves-annotation-space-on-the-wrong-side.md)
- Observed by: `just census ruby`, `constructs`; the twenty-four `(construct, length, writing mode)` combinations [`construct_matrix.rs`](../../crates/jlreq/tests/construct_matrix.rs) pinned as broken,
  and `crates/jlreq-core/tests/annotation_box.rs`

## The silence

§3.3.4 says where a reading goes relative to its base:

> The ruby is set above the base characters in horizontal composition, and to their right in
> vertical composition.

§3.3.9 says the same for emphasis dots and §3.7.1 for a superscript.
All three state a side,
and none of them states the *box*: no sentence of §3.3 says whether the room a line takes up includes the annotation beside it, or whether an annotation is drawn inside that room or into the gap between lines.
§2 designs the kihon-hanmen (基本版面) and its line gap, but this library composes a line rather than a page, and §2's own quantities never reach it.

So the specification fixes which side, and leaves open which coordinates.
That is the question, and it cannot be avoided: a composer has to emit a number.

## The reading

**A line's box holds everything the line draws.** The line's block extent is the sum of the room it reserves for its annotation, its own text, and the room it reserves on the opposite side; and those three occupy that extent in that order, starting at the line's own origin:

```text
block_origin                                  the annotation      room it reserves
block_origin + room                           the text            the line's own
block_origin + room + text                    the mirrored side   room for a subscript
```

The room is the largest block size among the annotations standing on that side of that line.
An annotation smaller than the room is drawn against the text rather than against the line's edge, so annotations of mixed size finish together where the text begins.

In vertical composition every step above runs the other way along the block axis, which is the ordinary axis mapping and not a second rule ([ADR 0011](../adr/0011-typed-axes-and-direction-as-a-datum.md)).

`jlreq_core::verify`'s `attachment-escapes-its-line` states it as an invariant of every layout, and `jlreq::verify`'s `annotation-overlaps-another-line` states the consequence a renderer sees.

## Why

**Because the alternative is a line that does not contain itself.** Before this reading the room was reserved after the text and the annotation was drawn before the origin — the two sides of the line.
That is self-consistent only while consecutive lines carry equal annotation extent, and JLReq requires no such thing: 総ルビ (general ruby) annotates every kanji, パラルビ (para-ruby) annotates some, and a paragraph mixing them has lines of unequal annotation extent by construction.
A bare line followed by an annotated one had the second line's ruby drawn over the first line's characters, with no way for a caller to correct it,
because the coordinates are the composer's.

**Because a layout's first line must be inside the layout.** Drawing the annotation before the line's origin puts the first line's ruby at a negative block coordinate — outside `TextLayout::bounds`, which `docs/design/geometry.md` publishes as the region a renderer clips to.
A renderer honoring the published bounds clipped the first line's ruby away.

**Because it needs no second pass and no new quantity.** The other candidate ADR 0031 named — keep drawing before the origin and make the cursor advance by this line's text plus the *next* line's annotation — needs a pass back over placed lines, leaves the first line's annotation outside the layout anyway, and changes what `block_extent` means.
This reading changes where things sit inside an extent that already had the right value.

**Because three implementations reach it from this page.** ADR 0031 left the defect recorded rather than corrected because "every new value would be this project's invention, written into three implementations at once and into the cases that are supposed to check them."
The answer to that is the one the project already uses for an unstated question: publish the reading, implement it from the reading in each engine separately, and let the census arbitrate.
The Rust, OCaml and Racket engines were each moved by the same sentence — *everything placed against the line's own origin moves along the block axis by the room the line reserves* — and they answer the conformance suite alike, as they answered the census when this page was written.

The published expectations were moved by that same rule applied to the values already there,
not by reading an engine's output: each line's coordinates move by one constant, and that constant is the largest block size among the attachments that stood before the line's origin.

## What would change it

A sentence in a later JLReq revision, or in JIS X 4051, stating whether the ruby beside a line is part of that line's 行送り (line feed) or of the gap between lines.
§2.1's treatment of the kihon-hanmen is the nearest the document comes, and it is about page design rather than about the coordinates a line reports.

Evidence that a caller needs the other model — a design in which annotation overhangs the gap deliberately, so that the text grid stays even whether or not a line carries ruby — would not change this reading either; it would be a typed alternative beside it, the way every other JLReq alternative is ([ADR 0010](../adr/0010-prohibition-is-not-a-penalty-value.md)).
Nothing in the corpus witnesses one today.
