<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: what a layout reports where its numbers reach the edges of the integer contract, and which whole number an amount stated in ems becomes

- Applies to: `clamp_i32`, `Composer::place` and `placement::place_attachments` in [`pipeline`](../../crates/jlreq-core/src/pipeline.rs), `spec::scale_spec_units` and `spec::half_inline_size` in [`spec`](../../crates/jlreq-core/src/spec.rs), `adjustment::frame_trim`, and the halves of an em a ruby reading and an emphasis mark take, `ruby::half_rounded_up` and `Size::half_rounded_up`; the same arithmetic in [`engines/ocaml/lib/pipeline.ml`](../../engines/ocaml/lib/pipeline.ml), and in [`engines/racket/spacing.rkt`](../../engines/racket/spacing.rkt), [`engines/racket/adjust.rkt`](../../engines/racket/adjust.rkt), [`engines/racket/compose.rkt`](../../engines/racket/compose.rkt), [`engines/racket/ruby.rkt`](../../engines/racket/ruby.rkt), [`engines/racket/ornament.rkt`](../../engines/racket/ornament.rkt) and [`engines/racket/protocol.rkt`](../../engines/racket/protocol.rkt); the integer contract of [conformance](../design/conformance.md) states the rules below as its own and points here for the argument
- Standing: `Unstated`.
  JLReq states its amounts as fractions of the character size and states no integer anywhere; the conformance protocol carries every number as an `i32` in the caller's unit and said until now neither what a response carries where an exact number lies outside that range nor which integer a fraction becomes.
- JLReq: §2.4.2, §3.1.2, §3.8.1, §3.8.4; Appendix B, Appendix D, Appendix E
- Observed by: `just census magnitude`, whose variants move one number at a time to an edge of the contract at every class pair, and the fixed paragraphs it adds, among them four whose block coordinates stand back inside the range after a line origin past it and seven whose annotations stand beside a base past it; `crates/jlreq-core/tests/integer_contract_edges.rs`.

## The silence

JLReq states every amount as a fraction of a character size — "half-width (half em)", "quarter em spacing", "one third em spacing" — and every length as a multiple of one: §2.4.2's "Line length should be multiples of the character size".
It never states a length as an integer, because a page has no integers in it.

An implementation does.
[ADR 0007](../adr/0007-two-scalars-and-the-fixed-point-unit.md) holds every amount JLReq states as a whole number of units of 1/720 em, which is exact for every fraction JLReq names, and holds every length the caller states as a whole number of the caller's own unit.
The conformance protocol carries both as the caller's integers: "every scalar that crosses the protocol boundary is a bounded `i32` in the caller's unit" ([conformance](../design/conformance.md), "The integer contract"), and "intermediate sums and products stay in a wider integer".

Three things follow that nothing stated.

- **An amount in ems becomes an amount in the caller's unit, and a unit of 1/720 em does not always divide the caller's em.** At an em of a thousand units a half em is five hundred and a third of an em is 333⅓; at an em of seven units a half em is 3½.
  ADR 0007 says each resolution is "rounded on its own rather than through a carried remainder", and says nothing about which way.
- **A layout can be wider than the largest number a response carries.** Every cluster may be as wide as 2^31 − 1 units and a line may hold 65,536 of them, so a line's width, and every position on it past the first few clusters, can lie far outside the range a response field holds.
  The contract says what a request may state and what an intermediate sum may reach, and not what a response reports once an exact number no longer fits it.
- **`layout.overfull` compares a width with the measure, and the width a layout reports may not be the width the line has.** [nothing-before-the-line-head](nothing-before-the-line-head.md) says the diagnostic reports "any line past the measure", and a line past a measure of 2^31 − 1 reports an extent no larger than the measure once its extent is held in the range.

## The reading

### Which numbers the reading holds an engine to

A **step** is the number a response reports as a cluster's `advance`, what reaches the next cluster: the cluster's own advance with the space Table 1 and §3.1.2 put after it, the space of Table 1's line-end column where it ends a line, and its body alone where it ends one of a warichu's or a furiwake's sublines.
A construct's **own extent** is what a construct sets as one object: a warichu's or a furiwake's block, a tate-chu-yoko run's height across the line, a jidori's cells, an annotation's run of characters.

The reading holds an engine to every number of its answer for every request in which every step and every construct's own extent, computed exactly, is at most 2^31 − 1.
Every request of the conformance suite and of every census is one of these.
Within them a line's width, the positions of its clusters and trims and of the annotations beside them, the block extent of a line with its annotations, the block origins of its lines and every block coordinate on them can all pass 2^31 − 1, and the next two rules say what is reported then.
A request with a single step or a single construct past 2^31 − 1 — one cluster of 2^31 − 1 units followed by a character Table 1 puts space before, one warichu note longer than the largest length — is outside the reading, and no case or census asks it.

### Every reported number is its exact value, clamped

An engine computes every number of a layout exactly, from the request's integers and the amounts below, in integers wide enough that nothing it adds or multiplies is ever held at a bound on the way; 64 bits are enough for every sum of steps a request can state.
It reports each number clamped to the range a response carries: the number itself where −2^31 ≤ *x* ≤ 2^31 − 1, 2^31 − 1 where *x* is greater, and −2^31 where *x* is less.

- Each number is clamped from its own exact value and from nothing already clamped.
  A cluster's `inline` is its exact position, the sum of the exact steps and adjustments before it on the line, clamped; it is never a clamped position plus an advance.
  An attachment's `inline` — that of a character of a ruby reading, a script or a reference mark, or of an emphasis mark — is its base's exact position with the attachment's exact offset from it, clamped, and a base an attachment is centered on or distributed over is measured between its characters' exact positions; it is never a clamped position of the base moved by an offset, nor set against a base measured between clamped positions.
  A line's `inline_extent` is its exact width clamped.
  A line's `block_extent` is its exact block extent clamped: the extent of its body, with the room its annotations take on either side of it added exactly.
  A line's `block_origin` is the exact sum of the exact block extents of the lines before it, negated in vertical writing, clamped; it is never a sum of reported extents.
  Every block coordinate on a line — a cluster's, a warichu's, furiwake's or tate-chu-yoko run's member's, an attachment's — is the line's exact block origin with the coordinate's exact offset in the line, clamped; it is never a clamped origin plus an offset, and never a clamped coordinate moved by the room the line's annotations take.
- The clamp changes no other number of the answer.
  Which arrangement the line-break search takes is decided on the exact widths [line-break-cost](line-break-cost.md) defines, which never pass 2^49 within the default limits, and every diagnostic is decided before anything is clamped.

So a line of four ideographs of 2,147,482,647, 1,000, 1,000 and 1,000 units on a measure of 2,147,483,647 sets them at 0, 2,147,482,647, 2,147,483,647 and 2,147,483,647, the last one's exact position being 2,147,484,647, and reports an extent of 2,147,483,647 and `layout.overfull`.

An annotation is reported the same way.
At an em of a thousand units, four ideographs of 2,147,483,647, 1,000, 1,000 and 1,000 units on a measure of 2,147,483,647, with mono ruby `にほ` of half-em characters over the second and the third, set each reading character a quarter em into its base, at 2,147,483,897 and 2,147,484,897, and both are reported as 2,147,483,647.
An offset from a base can bring an attachment back inside the range.
After an ideograph of 2,147,482,847 units and `の`, a third ideograph stands at 2,147,483,847, and mono ruby three half-em characters wide over it hangs a quarter em back over the kana: its first character stands at 2,147,483,597, which a response holds exactly, and the other two at 2,147,483,647.

Along the block axis, at an em of a thousand units, two lines of an ideograph 1,073,741,824 units tall each put the third line's exact origin at 2^31, which is reported as 2,147,483,647.
A warichu on that line over two notes 1,073,741,823 units tall stands 2,147,483,646 units across the line, and the line reserves its one em for it, so the warichu is centered on the line by standing 1,073,741,323 units before the line's origin: its first subline is at 2^31 − 1,073,741,323 = 1,073,742,325, a number a response holds exactly, and its second, and the ideograph at the origin, at 2,147,483,647.
In vertical writing an ideograph 2,147,483,647 units tall with an emphasis dot beside it, half its height rounded up, makes a line 2,147,483,647 + 1,073,741,824 = 3,221,225,471 units across; the line reports a `block_extent` of 2,147,483,647, and the next line's origin is −3,221,225,471, reported as −2,147,483,648.

### `layout.overfull` reads the exact width

A line is reported by `layout.overfull` — severity `warning`, jlreq `3.8.1`, the line's byte range — when its exact width is greater than the measure.
Its exact width is the number its `inline_extent` is clamped from: its line-head indent and any separation a ruby at its head needs, with the sum of the exact steps and adjustments of the line, less what hangs past the measure under `adjustment.hanging_punctuation = hanging`.
A line one unit wider than a measure of 2,147,483,647 reports an extent of 2,147,483,647 and is overfull; a line exactly as wide as that measure is not.

### An amount stated in ems is rounded up

An amount JLReq states as *u* units of 1/720 em that the composition sets or adjusts a line by — a Table 1 space, a reduction's limit in Appendix D, an expansion's ceiling in Appendix E or §3.8.4, a half em, a quarter em, a third of an em, the half of a ruby character §3.3.8 lets a reading reach beside a middle dot, the half-size mark §3.3.9 sets over a base character — resolved against an em of *E* units in the caller's unit is

> ⌈*E* × *u* / 720⌉,

the least whole number of units that is not less than the amount.
*E* is the inline size of the character whose em the amount is stated in, as the reading that states each amount names it; *u* is at least zero, and the product is exact, since *E* × *u* is below 2^42.

- Each amount is resolved on its own and the resolved amounts are added; no two amounts are added before they are resolved.
  A Table 1 cell whose terms stand in the ems of both characters resolves each term against its own em.
- A third of an em, 240 units, is ⌈*E* / 3⌉; a half em, ⌈*E* / 2⌉; a quarter em, ⌈*E* / 4⌉.
- At an em the fraction divides, the amount is exact and the rule changes nothing.
  At the thousand units to the em every census but `magnitude` states, every half, quarter and eighth is exact, and a third of an em is 334 units in every engine.
- The half-size emphasis mark §3.3.9 sets over a base character is half the base character's size on each axis, and each half is rounded up: ⌈*E* / 2⌉ across the line for the character's inline size *E*, and ⌈*B* / 2⌉ along it for its block size *B*.
  *B* is not an em an amount is stated in, and this is the one place the rule resolves against a block size: §3.3.3's ratio, which §3.3.9 inherits, halves the character as a whole, and resolving its two halves alike keeps a mark over a square character square.
  So a mark over a base character of 999 units square is 500 units square, and one over a character 2,147,483,647 units tall is 1,073,741,824 units along the block axis.

This is the composition's rounding, and it is the only one this page states.
The facade's resolution of a ruby size a caller states as a fraction of the base em is a conversion of the caller's own size into the size the composition is then given, not an amount the composition sets.
[em-fraction-rounding](em-fraction-rounding.md) holds the fraction as the nearest 720th and resolves that rational to the nearest integer length, the larger at a tie: at a base em of 1,024 a third is 341, while at 1,025 it is 342.
That differs deliberately from this page's round-up rule for an amount JLReq requires composition to set no smaller than stated; no request of the conformance protocol carries a fraction of an em, so no reference engine resolves one.

The half em §3.1.2 gives a character of a full-em frame is resolved the same way, and the rest of the advance is split by §3.1.2's sides.
A cluster of class cl-01, cl-02, cl-05, cl-06 or cl-07 on the full-em frame, whose advance *a* is greater than *h* = ⌈*E* / 2⌉ for its own em *E*, keeps *h* as its body, and the surplus *s* = *a* − *h* is trimmed from it:
all of *s* before an opening bracket (cl-01), all of it after a closing bracket, a full stop or a comma (cl-02, cl-06, cl-07), and for a middle dot (cl-05) ⌊*s* / 2⌋ before it and the other ⌈*s* / 2⌉ after it, so that the odd unit stands on the side Appendix D reduces first.
Where *a* ≤ *h* nothing is trimmed and [frame-normalization](frame-normalization.md)'s `layout.frame-contradicts-advance` reports the cluster.

At an em of seven units, `「亜」。` on the full-em frame with every advance seven and no break is set at 0, 4, 11 and 15, with steps of 4, 7, 4 and 8: each bracket keeps a body of four and trims three, and the full stop at the line end keeps four and takes the four of the half em Table 1 puts after it.
At an em of 858,993,457, `「亜` is set at 0 and 429,496,729: the bracket's body is 429,496,729 and its trim 429,496,728.
At an em of one unit every half and every quarter em is one unit, and a full-em bracket whose advance is its em of one has no room for §3.1.2's space.

## Why

**The contract's own sentence is a bound on what crosses the boundary, and a bound on a result is a clamp.** The conformance protocol exists so that two implementations can be compared number for number, and a number outside the range is one no response field holds; an engine that writes it anyway writes a response no other engine can agree with, which is what a census found.
There are three things an engine could do with a layout wider than its numbers: refuse it, wrap it, or clamp it.
Refusing needs a refusal the protocol does not have, and would answer nothing about the part of the line that does fit; wrapping reports a position on the far side of the page.
Clamping reports every number that fits exactly and every one that does not at the nearest number that does, so everything a caller reads within the range is true, and the one diagnostic that says a line is past its measure says so.

**The clamp is the last thing done, because a clamped number is a wrong number.** A position computed from a clamped position and an advance is off by whatever the clamp took, and not by a bound anyone could state.
Computing every number exactly and clamping each one on its way out is the only order in which a number inside the range is the number the line has.
The block axis is where this is easiest to miss: a warichu taller than its line is centered on it by standing before the line's origin, so a subline of a line whose origin is past the range can stand back inside it, and a line's annotations can carry its extent past the range when neither its body nor any annotation is past it.
A coordinate computed from a clamped origin, or a next line's origin computed from a clamped extent, is then a number inside the range that is not the number the line has.

**An annotation is held like the characters it annotates, because it is set against their exact positions.** An annotation stands at an offset from its base, and the offset can point back toward the start of the line: a reading wider than its base hangs back over the character before it, and a mark or a superscript wider than its base's advance stands before the base by half the difference.
A base past the range, measured between the positions it reports, is as wide as nothing, and a reading centered on it stands half its own width before it.
Set from the base's reported position, the annotation is then a number inside the range that is not the number the annotation has, and a caller has no way to tell it from one that is.
Nothing about an annotation makes its position harder to state than a cluster's: it is the base's exact position with an offset the engine computes anyway, and one exact addition and one clamp are all the rule asks of it.

**`layout.overfull` is §3.8.1's failure, and the failure is the exact width's.** §3.8.1 makes every line but a short last one the line length, and [line-break-cost](line-break-cost.md) counts a line past the measure first of everything because a reader sees it.
A line past a measure of 2^31 − 1 is past it by however much it is, and holding its reported width at the measure does not bring its text back inside; deciding the diagnostic by the reported width would say of the one line that most plainly fails §3.8.1 that it fits.

**An amount in ems is rounded up, so that no space JLReq states and no half em it gives a character is set smaller than stated.** Most of JLReq's amounts are spaces a reader is meant to see, or the least a line may reduce a space to: a half em after a closing bracket, the quarter em §3.8.3 reduces a Western word space no further than.
Where the caller's unit cannot state the amount exactly, one of the two whole numbers beside it has to stand for it, and the larger never sets a space smaller than JLReq asks for, nor lets a reduction take a space below the least JLReq keeps of it.
[nothing-before-the-line-head](nothing-before-the-line-head.md) rounds up the half em pattern ③ moves a line-head bracket by for the same reason.
The half em §3.1.2 calls a bracket's intrinsic width is the same kind of amount, and rounding it up keeps the character at least as wide as its body: the smaller half would set the bracket narrower than half its em and give the unit to the space beside it.
The half of a ruby character §3.3.8 lets a reading reach beside a middle dot, and the half-size mark §3.3.9 sets, are halves of a character too, and are rounded up with the rest rather than by a rule of their own.

**A ceiling is rounded up as well, and it can then be passed by less than one unit.** Appendix E and §3.8.4 also state amounts of the other kind, the most a line may open a space to: a half em or a third of an em §3.8.4 lets a space take "up to".
Rounded up, such a ceiling lets a space open by less than one unit past the fraction JLReq names, where rounded down it would stop less than one unit short of it; neither is the fraction, and nothing in JLReq prefers one error to the other at a limit on how loose a line may be made.
The reading rounds it up for two reasons that are its own and not the argument above.
One rule for every amount in ems means an engine resolves an amount without first deciding which kind it is, and a space and the limit it is adjusted against, when JLReq states them in the same fraction, stay the same number.
And rounding up is what every engine already answered for §3.8.4's third of an em, 334 units at the thousand-unit em every census but `magnitude` states, so any other direction would move answers the censuses already hold three engines to.

The difference is under one unit of the caller's, and a caller's unit is fine enough that nobody sees it — 1/64 of a pixel at the facade's 26.6 fixed point — so the reason to state it is that two engines have to answer the same number, and this is the number the product already answered everywhere.

**The odd unit of a middle dot's surplus trails, because Appendix D reduces the space after it first.** A middle dot's §3.1.2 space stands a quarter em on each side, and an odd surplus has one unit that cannot be split; putting it after the dot keeps the space before the dot the smaller, and it is the space after it that Appendix D's first stage gives back.

**The reading stops where a single object cannot be measured in the range.** A step or a construct's own extent past 2^31 − 1 is a single character or a single note that no response field can report, however the numbers around it are computed.
The Rust and OCaml engines hold such a quantity in the reported width while they add it up, so their positions after it are computed from a clamped number; making them exact would move no request a caller can make of the facade, whose lengths are pixels in 26.6 fixed point, where 2^31 − 1 units is more than thirty-three million pixels, and no case or census asks it.
The reading says where it stops rather than claiming an answer no engine gives.

## What would change it

A refusal in the protocol's vocabulary for a layout that does not fit its numbers — a response that answers "no layout" rather than a clamped one — would replace the clamp, with a case for each of the three edges: a line, a position and a block origin past 2^31 − 1.

A reading that reached a single step or a single construct past 2^31 − 1 would have to say whether the positions after it are computed from the exact step, and the Rust and OCaml engines would move with it.

A statement in JLReq, or a decision of this project, that an amount in ems is rounded to the nearest whole unit, or down, would move census requests at an odd em — the `magnitude` census's `unit-em`, `unit-em-break` and `odd-huge-em-break` variants — and, at an em of a thousand units, only a third of an em, 333⅓ units, which is 334 rounded up and 333 rounded either other way.

## Where the engines stood

Each of the first three is a `magnitude` census variant; `census/magnitude/cl-01+cl-03/past-the-edge` is one request of the first kind, `census/magnitude/cl-03+cl-03/edge-width-past` of the second and `census/magnitude/cl-01+cl-01/unit-em` of the third.
The fourth is four of the census's fixed paragraphs, and the fifth is seven more, `census/magnitude/attachment-inline-mono-ruby` among them.
Each engine that answered otherwise was corrected from this page, and all three answer every `magnitude` request alike.

- **The Racket engine reported numbers outside the range.** A line of an ideograph of 2,147,482,647 units, `〈` and `〜` on a measure of 2,147,483,647 was reported with an extent of 2,147,484,147; three ideographs of 2,147,483,647 units on one line with no break were reported with clusters at 0, 2,147,483,647 and 4,294,967,294 and an extent of 6,442,450,941.
  It was corrected from this page: [`engines/racket/protocol.rkt`](../../engines/racket/protocol.rkt) writes every number of a line, a placement, an attachment and a trim clamped from the exact value [`engines/racket/compose.rkt`](../../engines/racket/compose.rkt) computes, as the last thing done before the number is written.
- **The Rust and OCaml engines decided `layout.overfull` by the clamped extent.** `〜〜` followed by an ideograph of 2,147,481,648 units on a measure of 2,147,483,647, one unit wider than the measure, was reported with an extent of 2,147,483,647 and no diagnostic.
  The Rust engine was corrected with this page: `Composer::place` decides the diagnostic by the exact width `place_line` answers beside the line.
  The OCaml engine was corrected from it: `place_line` in [`engines/ocaml/lib/pipeline.ml`](../../engines/ocaml/lib/pipeline.ml) returns the line's exact width beside the line, and `compose` decides the diagnostic by it.
- **The Racket engine rounded an amount in ems down.** At an em of seven units `「亜」。` was set at 0, 3, 10 and 13 with steps of 3, 7, 3 and 6, and at an em of one unit a full-em bracket's half em was nothing and the whole of its advance was trimmed.
  It was corrected from this page: `em-amount` in [`engines/racket/spacing.rkt`](../../engines/racket/spacing.rkt), through `div-ceil` in [`engines/racket/arith.rkt`](../../engines/racket/arith.rkt), resolves every amount above, the half em of the full-em frame and the split of its surplus, the half of a ruby character beside a middle dot in `ruby.rkt` and the half-size emphasis mark in `ornament.rkt` included.
  The Rust and OCaml engines already did.
- **The Rust and OCaml engines computed block coordinates from clamped numbers.** Each added a line's clamped block extent into the next line's origin, and set a construct's members and a line's annotations from the line's clamped origin.
  `census/magnitude/block-origin-warichu`, the reading's warichu on a third line whose exact origin is 2^31, set the first subline at 1,073,742,324 where it stands at 1,073,742,325, and `census/magnitude/block-extent-emphasis-vertical`, the reading's vertical line after one 3,221,225,471 units across, stood at −2,147,483,647 where it stands at −2,147,483,648; `block-origin-warichu-vertical` and `block-extent-emphasis-warichu` are the same two in the other writing mode.
  The `block-axis-past-the-edge` paragraphs could not show it, because on a run of uniform lines nothing stands back inside the range once an origin is past it.
  The OCaml engine was corrected from this page: `place_line` returns the line's exact depth beside it, `compose` sums the exact depths into each line's exact origin, and every block coordinate of a line is computed from that origin and clamped on its own.
  The Rust engine was corrected from it after a review found it still did both: `Composer::place` sums the exact block extents `place_attachments` answers into each line's origin and hands the line that origin unclamped, `place_line` places the body and `place_attachments` each annotation as offsets from the line's origin, and `place_attachments` sets each block coordinate to the exact origin with its offset and the room the line's annotations take, clamped once.
  The Racket engine already computed every block coordinate exactly and clamps each as it writes it.
- **The Rust and OCaml engines set annotations from their bases' clamped inline positions.** The Rust engine set every ruby reading, emphasis mark, script and reference mark from the positions its bases reported, and measured each base between them; the OCaml engine set an emphasis mark, a script and a reference mark that way, and a ruby reading from the reported position of the base character its reading is anchored to.
  At `census/magnitude/attachment-inline-mono-ruby`, the mono ruby `にほ` above, the Rust engine set both reading characters at 2,147,483,397, where the OCaml and Racket engines set them at 2,147,483,647.
  At `attachment-inline-wide-ruby`, the reading hanging back over `の` above, the Rust engine set its first character at 2,147,482,897 and the OCaml engine at 2,147,483,397, where it stands at 2,147,483,597; at `attachment-inline-reference-mark`, a reference mark three half-em characters wide over a base at 2,147,484,647, both set its first character at 2,147,482,897, where it stands at 2,147,484,397 and is reported as 2,147,483,647.
  This page once exempted an attachment's inline position beside a base past the range, which no census asked and which contradicted the page's own rule; a review found it, and the page now holds that position like every other.
  The Rust engine was corrected from it: `place_line` keeps each cluster's exact inline position beside the one it reports, in `PlacedBody`, and `place_attachments` measures every base and sets every annotation from those exact positions, clamping each once.
  The OCaml engine was corrected from it: `place_line` in [`engines/ocaml/lib/pipeline.ml`](../../engines/ocaml/lib/pipeline.ml) keeps each cluster's exact inline position beside the one it reports, and `ruby_attachments`, `emphasis_attachments` and `ornamented_attachments` measure every base and set every annotation from those exact positions, clamping each once.
  The Racket engine already computed every annotation's position exactly and clamps each as it writes it.
