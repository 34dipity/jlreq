<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: which of §3.2.5 and the matrices states the space beside a tate-chu-yoko run

- Applies to: the cl-30 placement and adjustment rounds in [`pipeline`](../../crates/jlreq-core/src/pipeline.rs), [`engines/ocaml/lib/pipeline.ml`](../../engines/ocaml/lib/pipeline.ml), and [`engines/racket/compose.rkt`](../../engines/racket/compose.rkt)
- Standing: `Adjudicated` for the first silence — §3.2.5's own prose and the table its own sentence points at do not state the same rule, which is the `contradictory` permission `xtask/src/policy.rs` maps onto that standing — and `Unstated` for the relation to the two adjustment ladders and to §3.6
- JLReq: §3.2.5, §3.6, §B.1, §B.2, §3.8.2, §3.8.3, §3.8.4, ADR-0021
- Observed by: `just census tate-chu-yoko` for the cl-30 coordinates and `just census tabs` for boundaries beside a tab sign of the line

## The silence

§3.2.5 states the spacing beside a tate-chu-yoko run in its own words, in four amounts:

> In principle, when tate-chu-yoko is set after a comma (cl-07) or closing bracket (cl-02), or before an opening bracket (cl-01), half em spacing is added.
> In addition, when tate-chu-yoko is set after a full stop (cl-06) in the middle of a line, half em spacing is added.
> […] When tate-chu-yoko is set before full stops, commas or closing brackets, or after opening brackets, the inter-character spacing is set solid.

It then hands the subject to Appendix B, saying that the details are “described as a complete table in §B.”

Table 1's cl-30 row and column state those four and six more: a quarter em against a middle dot (cl-05) in both directions, and against cl-21, cl-24, cl-25 and cl-27 in both directions.
The prose does not say “and nothing else,” and the sentence pointing at the table does not say “except for what is stated above.”

The second silence is narrower.
§3.8.3's reduction ladder reads Tables 3 through 5 and §3.8.4's expansion ladder reads Table 6, and the matrices speak at cl-30 coordinates where §3.2.5's prose placed no space at all.
Table 3 states `1/4-0 stage 4` at `(cl-30, cl-05)`, while Table 6 states `1/4-1/2 stage 2` at `(cl-30, cl-27)`.
Neither section says whether “an opportunity” permits reduction below a natural zero or permits expansion from it.

§3.6 exposes the same missing relation in another shape.
A tab sign supplies the distance that puts its target string at a stop, but the matrices have only character-class coordinates and do not say whether either boundary touching the sign remains an independent inter-character adjustment site.

## The reading

**§3.2.5's prose is the whole of the natural spacing beside a run.**

The four amounts the section states are set, and the six additional amounts in Table 1's cl-30 row and column are not.

**Reduction is bounded by the spacing the line actually set.**

Tables 3 through 5 still decide the floor, stage and discrete character of a real term, but the capacity at the boundary is no greater than its current natural spacing.
At `(cl-30, cl-05)`, §3.2.5 set the boundary solid, so Table 3 supplies no space to give back and the capacity is zero.
A reduction never turns a zero gap negative and never places the two visible items on top of each other.

**Expansion remains a fact about the boundary and may open a naturally solid boundary.**

Table 6's `1/4-1/2 stage 2` at `(cl-30, cl-27)` applies from the zero that §3.2.5 set, with its ceiling measured against that actual zero.
This asymmetry is deliberate: Appendix D shrinks an existing term, while Appendix E states an opportunity at a coordinate independently of whether Table 1 put a term there.

**A boundary touching a tab sign of the line is not a character adjacency and is a site of neither ladder.**

The sign is the spacing mechanism that supplies the whole distance to the stop, not a visible character beside which Table 1 also places a gap.
Table 1 therefore contributes no separate natural amount on either side of a line's tab sign, and Tables 3 through 6 contribute no reduction or expansion site there.
Adjustment at genuine character boundaries inside either target string is unaffected.

“Of the line” has the same geometric meaning as in [tab-line-correspondence](tab-line-correspondence.md).
A U+0009 inside a vertical tate-chu-yoko, a warichu or a furiwake is stacked off the outer line and is not its tab sign, so its shaped advance and the ordinary character adjacencies around the containing structure remain.
A U+0009 inside a jidori does occupy a position along the line and is its tab sign.
The jidori still occupies exactly its declared number of cells: because no Table 1 amount was placed at a boundary touching the sign, no such amount is subtracted from the room the jidori distributes.

The boundary after a Western word space that collapses at a line edge is a neighboring but different question.
It remains published in [line-edge-word-space](line-edge-word-space.md), with the line-head safety consequence in [nothing-before-the-line-head](nothing-before-the-line-head.md).

## Why

**A section that states four amounts in its own words has decided them.**

§3.2.5 is not merely a summary of Table 1's cl-30 row, because it carries a condition the matrix cannot express: the half em after a full stop applies only in the middle of a line.
Treating its prose as the specific rule and the Appendix B sentence as a pointer preserves that condition and gives every sentence work to do.

**§3.8.2 describes reduction as shrinking spacing that has been secured.**

Its Japanese calls reduction the processing that shrinks the prescribed amount of space, and ADR-0021 records the same model: a reduction belongs to a stated term because there is nothing to reduce where no amount was stated.
The matrices can determine how far an amount may shrink without manufacturing the amount they are supposed to shrink.

The former face-value reading produced geometry that cannot be an ideal typesetting result.
A naturally solid tate-chu-yoko boundary could be reduced by a quarter em, putting the run inside its neighbor, even though no hanging or overlap rule permits that result.
A range whose lower end is zero describes the smallest remaining gap, not permission to continue below zero.

**Expansion has a different carrier.**

Table 6 has one cell per class pair and no preceding/trailing owner, and 296 of its opportunities occur where Table 1 is solid, as ADR-0021 measures.
Suppressing a cl-30 expansion merely because the natural gap is zero would revive the carrier defect that ADR corrected.
The coherent rule is therefore to start from the actual gap and grow toward Table 6's ceiling.

**A tab stop is an exact layout position.**

§3.6 defines a tab sign of the line through the position of its target string, while Appendix A gives U+0009 no character class at all.
Inventing a character class for the sign solely to address a matrix cell creates a second gap inside the distance §3.6 already owns, and changing that gap after the stop was resolved moves the target away from its declared position.
Treating the sign as the spacing mechanism itself leaves one carrier for one distance and keeps the public stop exact.
Whether a U+0009 is such a sign follows the coordinate test already published for its containing structure; spelling the scope this way preserves the geometry of text a structure stacks away from the outer line and the exact extent of a jidori on it.

## What would change it

A revision of §3.2.5 that says either “and no other spacing is added” or “the amounts in §B apply in addition” would settle the first reading directly.
Evidence that publishers set one of the six additional natural amounts in practice would be recorded as a conformance disagreement rather than silently changing the selected reading.

A revision of §3.8.3 saying that a matrix cell may create a negative gap would reverse the reduction reading, although it would also need to explain how that differs from overlap.
A revision of §3.8.4 tying its opportunities only to terms already present in Table 1 would reverse the expansion reading and ADR-0021 together.

A definition of a tab sign of the line as a character with a named Appendix A class, or a sentence making inter-character adjustment part of the distance on either side of the sign, would reopen the tab boundary.
Until then, the target position §3.6 states is the observable contract and the sign owns the complete distance that realizes it.
