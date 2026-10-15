<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Finding: how ADR 0017's normalization was reached, and what it moved

- Applies to: `jlreq_core::Frame`, `jlreq_core::Line::trims`, `jlreq_core::Trim`,
  `jlreq_core::TrimSide`, `spec::full_em_trim_weights`, `pipeline::adjustment::frame_trim`,
  `xtask/src/conform.rs`'s `check_trims` and `frame_pairs`
- Standing: `Adjudicated` by [ADR 0017](../adr/0017-normalized-line-geometry.md); the decision stands and is implemented
- JLReq: §3.1.2, §3.3.8, Table 1

## What ADR 0017 decided

> A caller-declared frame that already contains a conditional space is normalized by
> subtracting that amount, and the subtraction is reported: `Line::trims` names the item,
> the amount, the side it came off, and the rule that states it.

The ADR's own Context says why this matters at scale rather than at the margins: §3.1.2 covers commas (cl-07), full stops (cl-06), opening brackets (cl-01), closing brackets (cl-02) and middle dots (cl-05) — the five commonest punctuation classes in Japanese — so a disagreement about them is "a systematic half-em error across the whole corpus rather than an edge case."

## What 0.1.0 did before this

Measured at the time, with the same fixture `crates/jlreq-core/tests/frame_normalization.rs` now states the corrected values in: a comma and an ideograph, both supplied at one em, composed under `Style::jlreq_2020()`.

| declared frame | line extent | `、` advance | `日` advance |
| --- | --- | --- | --- |
| `Frame::FullEm` | 2500 | 1500 | 1000 |
| `Frame::HalfEm` | 2500 | 1500 | 1000 |
| `Frame::Proportional` | 2500 | 1500 | 1000 |

The declared frame changed nothing that reached the caller.
Four facts explained the table,
and each was checkable:

1. **`Frame` reached only classification.** `spec::narrow_by_frame` narrowed the candidate classes for cl-01, cl-02, cl-05, cl-06 and cl-07 by whether the advance stated the character's width.
   Nothing downstream of it consulted the frame again.
2. **The space was only ever added.** `spec::table_one_space_components` returned amounts that the boundary computation added.
   There was no subtracting path anywhere in the core.
3. **No validation detected the contradiction.** ADR 0019 refers to a `FrameContradictsAdvance` error as something the design no longer needs; the identifier appeared nowhere in the workspace but in that sentence, so a caller declaring `FullEm` with a half-em advance was neither normalized nor refused.
4. **The report had no carrier.** `jlreq_core::Line` stated seven things and `trims` was not among them.
   `docs/design/api-spine.md` did not name it either.

The conformance side was written and idle in the same way, and in two places rather than one.
`xtask/src/conform.rs`'s `check_trims` validated that each `trims` entry cites §3.1.2 or a Table 1 cell such as `B.1@cl-05,cl-05` — and neither `suite.ndjson` nor `protocol.schema.json` contained the word, so it ran against fixtures only.
`frame_pairs`,
which states the whole assertion, only ever read the *retired* Rust-only corpus's `input` and `permitted` keys, so it could not have reached the published suite even once a case carried the field.

## What it does now

The same fixture, corrected:

| declared frame | line extent | `、` advance | `日` advance | `trims` |
| --- | --- | --- | --- | --- |
| `Frame::FullEm` | 2500 | 1500 | 1000 | 500 after cluster 0 |
| `Frame::HalfEm` | 2500 | 1500 | 1000 | — |

The extent and the placements are the same on either frame, which is the point: the two declarations describe one geometry and the trim is what tells them apart.
`、日` supplied at one em composes to an extent of 2000 rather than 2500, and the comma steps one em — half its own and half the space §3.1.2 states.

**The rule is readable off §3.1.2 and needs no invention.** The section states the intrinsic advance ("half-width (half em)") and, in its own next four sentences, which side the rest stands on: after a comma, after a full stop and after a closing bracket; before an opening bracket; before **and** after a middle dot, a quarter each.
So a cluster declared `Frame::FullEm` is trimmed by its own advance less the half em, split by those weights —
nothing assumes an em the caller did not supply, which is what ADR 0002 asks.
A declared ideographic frame over an advance that cannot hold the space is neither trimmed nor refused but reported, as `layout.frame-contradicts-advance`: ADR 0002 does not let this library rewrite a measurement to fit a declaration, and ADR 0019's withdrawn `FrameContradictsAdvance` error was missing exactly this third answer.

## The one question a first attempt stopped at, and the two sentences that settle it

A first attempt was written and withdrawn.
Six censuses — `spacing`, `break`,
`reduction`, `expansion`, `vertical` and `tate-chu-yoko` — converged across all three engines immediately.
`ruby` did not: 464 of the 37,030 ruby requests differed by a uniform quarter em, the smallest being `census/ruby/cl-01+cl-01/narrow-neighbors`.
The base cluster's step came out 500 in one engine and 750 in the other, and the difference was not the trim — every engine trimmed the bracket to its half em — but the ruby overhang budget computed beside it.

That looked like a reading: §3.3.8 measures an overhang in the em of the ruby character and the *permission* turns on the neighbor, and no sentence seemed to settle whether the neighbor's width in that arithmetic is the caller's supplied advance or the normalized one.

It is not a reading.
§3.3.8 states two separate permissions with two separate bounds, and reading them together answers it:

> When the adjacent character is one of the closing brackets (cl-02), full stop (cl-06) or
> comma (cl-07) after the ruby object, or one of the opening brackets (cl-01) before the
> ruby object, the ruby text may overhang the adjacent base character up to the full-width
> size of a ruby character. **Note that the overhang must not go beyond the closing brackets
> (cl-02), the full stop (cl-06), the comma (cl-07) or the opening brackets (cl-01)
> itself.**

> The ruby character may overhang the base characters and overhang **the half em spacing
> which is added after** closing brackets (cl-02), full stops (cl-06) or commas (cl-07), set
> before the target ruby object, up to the full-width size of a ruby character. … Note that
> when the half em spacing is reduced for line adjustment, the room for ruby character
> overhang is also compressed to the reduced spacing.

One permission is over the *character* and is bounded by the character.
The other is over the *added space* and is bounded by that space, down to whatever line adjustment left of it.
They are two things, and the section can only mean two things in a geometry where the character and the space are two things — which is precisely the geometry ADR 0017 chose.
In the caller's un-normalized full-em advance they are one thing, so the two permissions cannot be told apart, and an engine that measures the first one against the supplied em silently grants it the second one as well.

The 464 differences were therefore not a question but a defect: the Rust and Racket engines were missing §3.3.8's "must not go beyond the bracket itself" bound.
With the neighbor's own body — the normalized advance — as the ceiling on the character-hang branches, all three engines agree.

## A frame with no room for its space

A cluster whose class on the line is cl-01, cl-02, cl-05, cl-06 or cl-07 — a class a construct gives a character of its own is none of these — and whose frame is the full-em frame, its own where it states one and the paragraph's where it does not, holds §3.1.2's space inside its advance only where the advance is greater than its half em.
The half em is ⌈*E* / 2⌉ for the cluster's own inline size *E*, its own size where it states one and the paragraph's where it does not, rounded up as every amount in ems is ([integer-contract-edges](integer-contract-edges.md)), and that reading also says how the rest of the advance is split.
Where the advance is at most the half em, the cluster keeps its whole advance, nothing is trimmed from it, and `layout.frame-contradicts-advance` reports it: severity `warning`, jlreq `3.1.2`, and the cluster's byte range.

A layout reports one such diagnostic for each such cluster, line by line: first those of the line's clusters in the order of the clusters in the text, then the line's own `layout.overfull` where it has one, and `layout.widow` after every line.
The order is the text's and not the order the clusters stand in along the line, because a warichu's part sets its two sublines side by side, where the order along the line does not decide between their clusters.
So `「「`, two full-em brackets at an em of one unit with an advance of one each on a measure of one, is answered with two reports of `layout.frame-contradicts-advance`, bytes 0 to 3 and 3 to 6, and then `layout.overfull` for the line, and no trim; and a full-em `（` with an advance of 100 at an em of a thousand units is reported on its own.

Until the `magnitude` census asked it, only the Rust engine reported the diagnostic: the OCaml and Racket engines never did, and no case observed it.
`census/magnitude/cl-01+cl-01/unit-em` and every other request of the `unit-em` and `unit-em-break` variants whose pair holds one of the five classes carry it.
Both engines were corrected from this section.
In the OCaml engine `frame_contradicts_advance` in [`engines/ocaml/lib/pipeline.ml`](../../engines/ocaml/lib/pipeline.ml) names a cluster of the five classes on the full-em frame whose advance is at most its half em, which is exactly a cluster `frame_trim` takes nothing from, and `compose` reports each such cluster of a line before the line's own `layout.overfull`.
In the Racket engine `frame-contradicts?` in [`engines/racket/compose.rkt`](../../engines/racket/compose.rkt) names the same clusters, each recorded against the advance the caller supplied as its trim is, and every line reports its own before its `layout.overfull`.
All three engines now answer every `magnitude` request alike.
Case `3.1.2/full-em-frame-without-room-for-space-is-reported` now observes the ordinary-scale boundary directly: at an em of 1,000, a full-em opening bracket with an advance of 100 keeps that advance, carries no trim, and reports one warning over its byte range.

## How it was verified

- `just census-all`, over every census kind there was then, eleven of them, found zero differences among Rust, OCaml and Racket in all three pairings.
- The published suite carries the §3.1.2 frame pair `3.1.2/punctuation-between-ideographs/{half-em,full-em}-frame`: one text —
  `「日」、日・日` — declared on each frame, exercising cl-01 (trimmed before), cl-02 and cl-07 (trimmed after) and cl-05 (a quarter on each side) at once.
  `xtask conform`'s `frame_pairs` requires their expectations to be byte-identical apart from `trims` and the frame each one echoes back, so an engine that adds Table 1's half em to an advance that already holds it fails on the extent and one that shortens the advance in silence fails on `trims`.
- Case `3.1.2/full-em-frame-without-room-for-space-is-reported` holds the third answer, where the declared full-em frame has no room to normalize: keep the supplied advance, report the contradiction, and emit no trim.
- `check_trims` now runs over the published suite rather than over fixtures, so every trim in every case is held to §3.1.2 or to a Table 1 cell, names a side, and states a positive amount.
- `crates/jlreq-core/tests/frame_normalization.rs` composes six texts — `日、日`, `日。日`,
  `日「日`, `日」日`, `日・日` and `「日」、日。` — on both frames and requires identical placements, trailing and extent.

## Detection in the meantime

The trace's `space.boundary` events name the table, the class pair, the cell terms and the amount actually used:

```text
0021 space.boundary  L00 c2 b6..9 before=19 after=15 bsize=1024 asize=1024 bsolid=0 asolid=0 terms=0,0 applied=0 B.1@cl-19,cl-15
```

`crates/jlreq-core/tests/goldens/punctuation-mojikumi.txt` records those for the five classes byte for byte, so any movement in this area shows up as a golden diff rather than as a silent corpus-wide shift.
See [`design/tracing.md`](../design/tracing.md).
