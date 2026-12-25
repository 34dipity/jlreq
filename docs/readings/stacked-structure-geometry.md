<!--
SPDX-FileCopyrightText: 2026 jlreq contributors

SPDX-License-Identifier: MIT OR Apache-2.0
-->

# Reading: where a stacked structure divides, and what its own edges carry

- Applies to: the warichu and furiwake rounds in [`pipeline`](../../crates/jlreq-core/src/pipeline.rs), and the same rounds in [`engines/ocaml/lib/pipeline.ml`](../../engines/ocaml/lib/pipeline.ml) and [`engines/racket/structure.rkt`](../../engines/racket/structure.rkt)
- Standing: `Unstated`
- JLReq: §3.4.2, §3.4.3, §3.7.2, §B.2#13, §C.3
- Observed by: `just census constructs` (20,102 requests), the warichu and furiwake variants; the last two readings below by the third engine's convergence on the same census, and the block-axis and in-block readings by its `warichu-full-size`, `warichu-pair-inside`, `warichu-pair-inside-reduced` and `furiwake-pair-inside` variants ([#26](https://github.com/34dipity/jlreq/issues/26), [#27](https://github.com/34dipity/jlreq/issues/27));
  the precise measure of a warichu's part on a line by `just census construct-breaks`, whose `warichu` variants state a break inside a note at every class pair, and by the `warichu-bracket` requests of `just census relaxation`

## The silence

A warichu (§3.4.2) and a furiwake (§3.7.2) are the two structures that *divide*: each sets its own text on two or more sublines that run beside the line rather than along it.
Three questions follow from that and no sentence answers them.

**"A position where line breaking is permitted" does not say permitted by what.** §3.4.2 says a warichu divides at such a position.
Permitted by Table 2, which is what the phrase means everywhere else in JLReq?
Or permitted by the caller, who stated the paragraph's own break opportunities?
The two are different sets, and at least one boundary separates them sharply: §C.3 forbids a line to end after an opening bracket, and a warichu whose text opens with one has to divide somewhere.

**"Should not be longer" does not say what to do when nothing satisfies it.** §3.4.2:

> the length of the second line should not be longer than the length of the first line.

Whether that is a *bound* — a position that violates it is not a candidate, and a note with no satisfying position is left undivided — or a *preference* among the candidates is not stated.
It also does not say how two positions that balance equally are settled.

**Table 1's line-end column does not say what "the line" is when a structure ends.** The bracket that closes a warichu is the last character of the *structure*. Whether the space Table 1 states after it belongs to that bracket's own reported advance, or stands after the whole block, is a question about which object Table 1's columns are asked of, and Appendix B is written as though a line had no structures in it.
The same question is open at the structure's *first* character, and Appendix B answers it no better there: the space Table 1 states before an opening warichu bracket is stated in one em or the other, and the section does not say which of the bracket and the block it stands beside.

**§3.4.3 states the straddling case with two figures and no rule.** When a note will not fit on one base-text line, §3.4.3 says only that it

> will wrap onto the following line, and will be set as shown in Figure 148 or Figure 149

with the Japanese adding that both the order of the strings and 割注の行長 — the length of each of the note's own lines — are as those figures show.
A figure fixes one example.
It does not say how much of the note goes on the first base-text line when several divisions are possible, and above all it does not say how that choice ranks against everything else composition is deciding at the same boundary: a break that balances the note's two halves may leave the base-text line short, or push it past the measure.

## The reading

**§3.4.2's "a position where line breaking is permitted" is a position the caller stated.** A warichu divides at one of the request's own break opportunities where it offers any, and at whichever cluster boundary balances the two sublines best where it offers none — so the sentence is a restriction where the caller made one and nothing where the caller did not.
Table 2 is not consulted: a warichu divides after an opening bracket, which §C.3 forbids a line to end at.

**§3.4.2's balance sentence is a preference among the stated positions and not a bound on them.** Where every position the caller offered leaves the second subline longer, the least unbalanced of them is taken rather than the note being left undivided.
Two positions that balance equally are settled by the earlier one.

**A stacked structure's own last character carries no space, and the structure does.** The space Table 1 states after a closing warichu bracket stands after the whole block and is no part of the bracket's reported advance — visible at `(cl-29, cl-05)`, the quarter em a middle dot takes after a warichu.
The same holds at the end of every subline: the character that ends one takes nothing after it, and Table 1's line-end column is asked of the line and of nothing else.

**A stacked structure's own *first* character carries no space either.** The reading above holds unchanged at the opening bracket: an amount Table 1 states in the bracket's own em stands before the whole block and is no part of the bracket's reported advance, while an amount stated in the *neighbor's* em is the neighbor's and stands where the neighbor puts it.
A structure has two edges and they are the same edge twice.

**The block a structure makes is not a depth the line reports.** A warichu's sublines run *beside* the line, so however deep they come to, the line's own block extent is the one the paragraph set — a note whose members are set at the paragraph's own em rather than at the half em §3.4.2's own sizing comes to makes a block two ems deep and leaves the line one em deep.
The sublines' own extents are the block's business and the line reports its own.

**A character *inside* the block is spaced like any other, and its advance is the step that reaches the next one.** §3.4.2's note is ordinary text of the note, so the boundary between two characters of one subline carries Table 1's ordinary amount, and the advance the character before it reports is its own body plus that amount — exactly what it would report standing beside the line.
The character that *ends* a subline reports its body alone,
because nothing of that subline stands after it.
Neither ladder reaches such a boundary:
§3.8.3 and §3.8.4 adjust the spacing of the line, and space inside a block was never the line's to give back or to open.

**The *seam* where two sublines meet is one of those boundaries, and neither ladder reaches it either.** The character that ends the first subline and the character that begins the second are adjacent in the text, so Table 1 states an amount between them like anywhere else — and that amount stands nowhere at all: the one before it reports its body alone and the one after it begins its own row at the row's own origin.
A ladder offered that boundary divides the line's arrears over a place with nothing to give and recovers only the share it charged elsewhere, so a line that needed 250 units back gives back 125 and reports itself overfull.
The seam is the block's, by the same sentence the block's interior is: what makes a boundary the line's is that the line was composed from it, and the line was composed from neither.

**Measured precisely, a warichu's part on one line is this.** The part is the whole warichu, or what a line break inside it leaves on the line.
Its *interior* is its clusters on that line less a cluster declared `warichu-bracket` at the warichu's own first position and one at its own last position, each where the part holds it.
The interior divides into two sublines at one boundary between two of its clusters that is not inside a tate-chu-yoko run, and where it holds fewer than two clusters it does not divide and the second subline is empty.
A subline's *length* is the sum over its clusters of each one's body — its advance less the space §3.1.2's full-em frame holds inside it ([integer-contract-edges](integer-contract-edges.md)) — and the Table 1 space at the boundary after it, except that the cluster that ends the subline adds nothing after it, and a Western word space that begins or ends the subline counts nothing.
The division is at a boundary where the request states a break of any kind, where the interior has one, and at any boundary where it has none; among those, one where the second subline is no longer than the first is taken before one where it is longer, then the one where the two lengths differ least, then the earliest.
The part's advance on the line is its opening bracket's body where the part holds it, the longer subline's length, its closing bracket's body where the part holds it, and, where the part does not end the line, the Table 1 space after the part's last cluster — the closing bracket where the part holds it and the interior's last cluster where it does not.
So the part a break leaves on a line, `」` alone at the end of `日` and a note of `」日` broken inside it, is half an em wide, and the line is an em and a half; and `前（字。）後`, the note `字。` between two brackets declared `warichu-bracket` at a thousand units to the em, divides into `字` and `。`, is an em wide, and puts the closing bracket at 3,000.

**A structure's two edges are two different characters, and Table 1 is asked of each at its own end.** That a structure's own space belongs to the structure says whose the amount is;
it does not say which character the amount is looked up under.
The amount before the block is Table 1's answer at the block's *first* character and the amount after it is Table 1's answer at its *last*. A note that opens with a closing bracket and ends with an ideograph is a closing bracket to what precedes it and an ideograph to what follows it, and an implementation that gathers a structure's clusters into one object of the line has to carry both classes, because one class cannot answer at both ends.

**§3.4.3's balance is a demerit in the paragraph's own objective, ranked below an overrun and weighed against a short line.** A break inside a warichu carries a cost proportional to how unevenly it divides the note: for each cluster of imbalance, what a line that is not the last costs under `least-adjustment` when it is one em short ([line-break-cost](line-break-cost.md)).
It is charged in the same part of the cost as every shortfall, and that part is compared only between arrangements that run equally far past the measure, so no balance ever buys an overrun, at any number of clusters.
A line that is merely short, and not the last, costs the square of its shortfall counted in parts, 720 to the paragraph's em, times a hundred under `least-adjustment` and two hundred under `even-texture`.
So one cluster of imbalance outweighs a line short by less than an em under the first, and by less than 1/√2 em, about 0.71 em, under the second — either range is the one a line's shortfall reaches in practice — and is outweighed by a line short by more.
The balance is a consideration and not a constraint, and it is the last of the three to be consulted.

## Why

**A subline is not a line, so Table 2's answer is about something else.** Table 2 states where a *line* may end, and §C.3's prohibition on ending after an opening bracket is a rule about what a reader sees at the right edge of the measure.
A warichu's two sublines are set one above the other inside one position on the line; nothing about them is a line edge in the sense §C.3 is written for.
Consulting Table 2 would import a rule from a geometry the structure does not have, and would make some warichu texts — one that begins with an opening bracket and holds three characters, say — undividable for a reason that has nothing to do with what a reader would see.
The caller's own break opportunities, by contrast, are statements about *this text*, which is what §3.4.2's sentence is looking for.

**"Should" is the specification's own word for a preference.** JLReq distinguishes what is necessary from what is preferred throughout, and §3.4.2 chose the weaker form here.
A bound reading would have to say what happens when the bound cannot be met, and the only two answers available — leave the note undivided, or overflow — are both worse than an unbalanced division and neither is stated.
Taking the earlier of two equal positions is the tie-break that needs no further rule: it is the order the text is already in.
The `constructs` census gives a warichu four half-em characters in one variant and five in another for exactly this reason — the sentence is satisfiable at four and not at five, which is where it stops being a bound and starts being a preference.

**Table 1's columns are asked of the line, and a structure is one object on it.** The whole of how a stacked structure participates in a line is that it occupies one position: it takes one advance, it is one thing to spacing, breaking and adjustment.
If the closing bracket's own advance carried the trailing space, then the block's reported width and the width the line was measured at would be two different numbers, and a caller reading back the geometry would find the structure ending in a place the line does not agree with.
§B.2 note 13 names four edges and two of them are the warichu's own, which is the specification acknowledging that a warichu has edges of its own — and an edge of its own is not the line end.

The opening bracket follows from that same sentence and not from a second argument.
If the closing bracket's advance excludes the trailing space because the space belongs to the block, the opening bracket's advance excludes the leading space for the identical reason;
giving the two edges different rules would make a structure's reported width depend on which end of it a caller measured from.
What does the work at both edges is whose em the amount was taken from — the same distinction [ruby-overhang-permission](ruby-overhang-permission.md) draws for a Table 1 `hang` term — and it is drawn once for the structure rather than twice for its brackets.

**The block axis is the same sentence read across the line instead of along it.** "One position" is a statement about how much of the line a structure is, and a line has two extents.
If the sublines' own heights summed into the line's, a caller could make a line taller by writing a longer note into it — and §3.4.2's own subject is a note set *inside* a line rather than one that pushes the lines apart.
The sublines are not lines of their own,
so what they cover is not a height the line has to make room for, exactly as their combined width is not a width the line advances by.
It is the same argument that keeps the closing bracket's trailing space off the bracket, applied to the axis the section never spells out separately.

**Inside the block, there is no structure to be at the edge of.** The two readings above withdraw a space because the character stands where the *line* stops and the block begins;
between two characters of one subline there is no such edge, and the note is text being set.
Table 1 is what sets text, so it answers there like anywhere else, and an engine that withheld it would be composing the note by a rule the specification states for nothing.
The advance follows from the same place the line's own advances do: the number an implementation reports as a character's advance is the number that reaches the character after it, and an answer whose advances did not add up to its own positions would be two geometries at once —
the defect [#24](https://github.com/34dipity/jlreq/issues/24) records.
The ladders are the other half of it: a boundary the line was not composed from is not a boundary the line can adjust, which is why the two of them read the *line's* geometry and stop at the block.

**The seam is that same sentence at the one place two engines read it differently.** It is the only boundary of a block that is neither strictly interior to a subline nor at the block's edge, so an implementation can reach it by asking Table 1 about two adjacent characters without ever asking which object they are adjacent *on* — which is exactly what [#26](https://github.com/34dipity/jlreq/issues/26) records two of the three reference engines doing differently.
The reading above settles it against the ladder for the reason the interior boundaries were settled: the test is not whether Table 1 states an amount but whether the line put one there, and at the seam no engine puts one anywhere.
A ladder whose sites are boundaries Table 1 names rather than boundaries the line was composed from will divide arrears over sites that cannot pay them, and the line it hands back is over its own measure by exactly the share those sites were charged.
That is not a second reading of §3.8.3; it is an answer that contradicts its own diagnostic, and the census variant `warichu-pair-inside-reduced` is what holds it.

**One object on the line, two characters at its ends.** The reason the two edges are the same edge twice is that a structure's reported width has to be the width the line was measured at — an argument about *ownership*, which is silent about the lookup.
Table 1 is a matrix over two occurrences, and the two occurrences at the boundary after a block are the block's last character and whatever follows it; nothing in §3.4.2 or §3.7.2 suggests the first character stands in for the last.
A warichu never had to state this, because its members remain occurrences of the line and each is asked at its own position; a furiwake composed as one object does, and an engine that gave that object one class answered the boundary after it with the class from the other end ([#27](https://github.com/34dipity/jlreq/issues/27)).
The two mistakes that follow — an in-row amount left out of the block and the block's far boundary read at its near class — cancel in the line's own width at any coordinate where the two amounts happen to be equal, which is why the shape had to be swept over every class pair before it could be seen at all.

**A figure is an example, and an example cannot outrank the measure.** §3.4.3 shows what a straddling note looks like when it comes out well.
Reading its balance as a *requirement* would put a rule about a note's own two lines above the rule that a line of base text fits the measure, and JLReq nowhere lets an inserted note make its host line overrun.
Reading it as *nothing* leaves the section's own sentence — which fixes the order of the strings *and* the length of each of the note's lines — with nothing to fix, and §3.4.2's "as near as possible the same" would then govern a note that fits one line and abandon one that does not.
A demerit is what sits between the two:
it is the form a preference takes in a paragraph-wide objective ([adjustment-preference](adjustment-preference.md)), it composes with the terms already there, and it decides exactly the cases where the alternatives are otherwise equally good —
which is what a figure without a rule is asking for.

Ranking it above a line short by less than an em rather than below follows from what the two are about.
A slightly short line is a cost the paragraph pays once and a reader barely registers; an unevenly divided note is visible as a shape, and the note's own shape is the only thing §3.4.3 states an opinion about at all.
Ranking it below an overrun needs no argument past the measure being a bound.

## What would change it

A revision of §3.4.2 that names Table 2 explicitly, or that says "a position where the text permits line breaking", settles the first reading in either direction; a conformance case for a warichu whose text opens with a bracket would carry both answers as `disagreements` today.
A revision that changes "should not be longer" to a requirement, and states what an unsatisfiable requirement does, settles the second.
For the third, an Appendix B legend that distinguishes the end of a *line* from the end of a *structure* — or a note in §3.4.2 saying whose advance the trailing space is part of — would move the reading into the transcription,
where it belongs, because it is a fact about how the matrix is addressed rather than about what a warichu is.
That same legend settles the fourth reading in the same stroke: the two edges are one question and a note about either of them answers both.

A sentence in §3.4.2 stating how deep a line carrying a note is, or an Appendix B legend that says whether the matrix is asked between two characters of one subline, settles the two readings above in the same stroke: both are questions about which object a rule is addressed to, and both were reached by measurement before anything was written down here ([#23](https://github.com/34dipity/jlreq/issues/23),
[#24](https://github.com/34dipity/jlreq/issues/24)).

The same legend settles the seam and the two edges' classes, and would settle them in either direction.
A sentence in §3.8.3 saying what a boundary of a *line* is — or an Appendix D note saying whether a reduction stage may be offered a coordinate no amount stands at — decides whether the ladder reaches the place two sublines meet; today the only argument against it is that the line was not composed from it, which is this project's own and not the specification's.
A note in §3.4.2 or §3.7.2 saying which of a structure's own characters the amount beside the structure is looked up under decides the other; an implementation that read both edges at the first character would answer a warichu one way and a furiwake another unless it also stopped composing the furiwake as one object, which is how the disagreement was found ([#26](https://github.com/34dipity/jlreq/issues/26),
[#27](https://github.com/34dipity/jlreq/issues/27)).

For the fifth, a sentence in §3.4.3 that states what its figures show as a rule — how much of a note goes on the first base-text line, and what yields to what when a division that balances the note costs the line something — settles it.
Any weighting is publishable, and the one above is this project's; an implementation that ranked the balance above the measure, or ignored it, would differ from this one on a paragraph whose note cannot fit one line.
`3.4.3/warichu-straddles-balanced-main-lines` fixes that shape at one measure; the `constructs` census is what asks it at the measures where the balance and the line's own quality pull in opposite directions.

## Where the engines stood

The Racket engine measured a warichu's part on a line otherwise than the paragraph on the precise measure above, at every coordinate where a subline ends with a character that has a space after it, and the `construct-breaks` and `relaxation` censuses were the first to put one there.
The Rust and OCaml engines answered as above.

- The part a line break leaves on a line, ending with a closing bracket, a full stop, a comma or a middle dot: `日` and a warichu over `」日` with a break between the two, on a measure of two ems, was a line two ems wide where it is an em and a half, the closing bracket's half em after it counted into the part's advance although the bracket reports its body alone (`census/construct-breaks/cl-02+cl-01/warichu/very-loose-allowed` and every `warichu` request whose first member is one of those classes).
- The note's last character before a closing warichu bracket: `前（字。）後` put the closing bracket at 3,500, the half em Table 1 states after the full stop counted into the part although the full stop ends its subline (`census/relaxation/warichu-bracket/cl-06-3002/before-the-closing-bracket/very-loose/reclassify`); `前（字 ）後`, with a Western word space as the note's last character, put it at 2,250 where it stands at 3,000.
- The division of a note with no break stated in it: `前（あいう、え）後`, the brackets declared `warichu-bracket` and every character a full em, divided the note into `あい` and `う、え`, whose second subline is the longer, where it divides into `あいう` and `、え`.

It was corrected from this page.
`subline-measure` in [`engines/racket/compose.rkt`](../../engines/racket/compose.rkt) measures a subline with nothing after the cluster that ends it and nothing for a Western word space at either of its edges, and `balanced-split` in [`engines/racket/structure.rkt`](../../engines/racket/structure.rkt) takes a division whose second subline is no longer than the first before one whose second is longer, then the one whose lengths differ least, then the earliest.
The three engines now answer every `construct-breaks` and `relaxation` request alike.
