<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: where an emphasis mark stands when its base character is inside a warichu

- Applies to: the emphasis round in [`pipeline`](../../crates/jlreq-core/src/pipeline.rs), and the same round in [`engines/ocaml/lib/pipeline.ml`](../../engines/ocaml/lib/pipeline.ml) and [`engines/racket/ornament.rkt`](../../engines/racket/ornament.rkt)
- Standing: `Unstated`
- JLReq: §3.3.9, §3.4.2
- Observed by: no census and no case.
  The `constructs` census sets one construct per request, so it never puts an emphasis run inside a warichu; the input below reproduces it, and it is where the reference engines part.

## The silence

§3.3.9 places an emphasis mark against its base character in two directions:

> The character size of emphasis dots is the half size of the base characters to be emphasized.
> Emphasis dots are attached to the right of the base characters in vertical writing mode, or above them in horizontal writing mode.
> The center of emphasis dots is aligned with that of the base characters.

[ornamented-complex-geometry](ornamented-complex-geometry.md) reads "the center of the base characters" along the line.
Neither sentence says where the mark stands *across* the line when its base character is not on the line itself but on one of a warichu's two sublines (§3.4.2).
On the second subline, "above" the base character is the first subline, and on either subline, "above" it is inside the block the warichu makes.

## The reading

**Across the line, a mark whose base character is inside a warichu stands where a mark on a character of the line itself stands: beyond the whole block, on the side §3.3.9 names, whichever subline holds its base.** It is not set immediately beside its own subline, and it is not set between the two sublines.

**Along the line, the mark follows its own base character**, centered on it as [ornamented-complex-geometry](ornamented-complex-geometry.md) reads for a character of the line, one mark per base character.

## Why

**A warichu is one position on the line, and the line is what §3.3.9's side is measured from.** §3.4.2 sets the note's text on sublines inside the line's own extent, and every other published reading of a stacked structure treats the block as one step of the line rather than as lines of its own ([stacked-structure-geometry](stacked-structure-geometry.md)).
The side of the line §3.3.9 names — the right in vertical writing, above in horizontal — is therefore the side of the line, and the mark goes there.

**The alternative puts the mark on top of text.** For the first subline the two readings coincide, because the side of the line §3.3.9 names is the side the first subline stands on.
For the second they part: a mark set immediately beside a second-subline character stands where the first subline's characters are.
Only the line's own mark position is free of the note's text on both sublines.

**Along the line nothing changes.** §3.3.9's centering is about the base character, and a base character inside a warichu has an inline position of its own like any other.

## What would change it

A figure or a sentence in §3.3.9 or §3.4 showing emphasis inside an inline cutting note would settle it; publishers' practice for emphasized text inside warichu is the evidence to look for.

**Where the reference engines disagree.** The Rust and OCaml engines set each mark over its own base character; the Racket engine sets every mark of an emphasis run inside a warichu at the inline position of the run's first base character, and agrees with the other two across the line.
The paragraph `あ注記注記` with a warichu over the four note characters at half size, one allowed break between the second and third of them, and an emphasis run over either pair reproduces it.
The half of this reading that is along the line is §3.3.9's own sentence — "the center of emphasis dots is aligned with that of the base characters" — so it is settled by the document, and the Racket engine's answer is the one to correct.
